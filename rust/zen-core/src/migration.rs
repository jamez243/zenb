// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Arc sidebar and bookmark migration helpers mirroring
//! `src/zen/migration/ZenMigrationUtils.sys.mjs`.

use std::collections::{BTreeSet, HashMap};

use serde_json::{Map, Value, json};

const ARC_DEFAULT_SPACE_ID: &str = "thebrowser.company.defaultPersonalSpaceID";
const ARC_DEFAULT_PROFILE: &str = "Default";
const MAX_TREE_DEPTH: usize = 32;
const ARC_TEXTURES: &[&str] = &["grain", "sand", "denim", "tweed"];
const MAX_SPACE_COLORS: usize = 3;

fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::Bool(true) | Value::Array(_) | Value::Object(_)) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
    }
}

fn non_empty_str(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn js_round_u8(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn normalize_path(path: &str) -> String {
    if path.is_empty() {
        return "/".to_owned();
    }
    let has_trailing = path.ends_with('/')
        || path.ends_with("/.")
        || path.ends_with("/..")
        || path == "."
        || path == "..";
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    let mut out = String::from("/");
    out.push_str(&stack.join("/"));
    if has_trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// Validates and normalizes an importable `http:`, `https:`, `ftp:`, or `file:` URL.
pub fn normalize_import_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let (scheme_raw, after_colon) = trimmed.split_once(':')?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "ftp" | "file") {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    if scheme == "file" {
        let rest = if let Some(after_slashes) = after_colon.strip_prefix("//") {
            after_slashes
        } else if let Some(after_slash) = after_colon.strip_prefix('/') {
            return Some(format!(
                "file://{}",
                normalize_path(&format!("/{after_slash}"))
            ));
        } else {
            return None;
        };
        let (authority, tail) = match rest.find(['/', '?', '#']) {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        };
        let (path, suffix) = match tail.find(['?', '#']) {
            Some(idx) => (&tail[..idx], &tail[idx..]),
            None => (tail, ""),
        };
        let host = if authority.eq_ignore_ascii_case("localhost") {
            ""
        } else {
            authority
        };
        if host.chars().any(|c| c.is_whitespace() || c == '\\') {
            return None;
        }
        return Some(format!(
            "file://{}{}{}",
            host.to_ascii_lowercase(),
            normalize_path(path),
            suffix
        ));
    }

    let after_slashes = after_colon.strip_prefix("//")?;
    let (authority, tail) = match after_slashes.find(['/', '?', '#']) {
        Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
        None => (after_slashes, ""),
    };
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    if hostport.is_empty() || hostport.chars().any(|c| c.is_whitespace() || c == '\\') {
        return None;
    }
    let (host_lower, port_opt) = if let Some(rest_v6) = hostport.strip_prefix('[') {
        let close = rest_v6.find(']')?;
        if close == 0 {
            return None;
        }
        let host_part = format!("[{}]", rest_v6[..close].to_ascii_lowercase());
        let after_bracket = &rest_v6[close + 1..];
        let port = if after_bracket.is_empty() {
            None
        } else if let Some(p) = after_bracket.strip_prefix(':') {
            if p.is_empty() {
                None
            } else {
                Some(p.parse::<u16>().ok()?)
            }
        } else {
            return None;
        };
        (host_part, port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        if h.is_empty() || h.contains(':') {
            return None;
        }
        let port = if p.is_empty() {
            None
        } else {
            Some(p.parse::<u16>().ok()?)
        };
        (h.to_ascii_lowercase(), port)
    } else {
        (hostport.to_ascii_lowercase(), None)
    };
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        "ftp" => 21,
        _ => 0,
    };
    let (path, suffix) = match tail.find(['?', '#']) {
        Some(idx) => (&tail[..idx], &tail[idx..]),
        None => (tail, ""),
    };

    let mut out = String::new();
    out.push_str(&scheme);
    out.push_str("://");
    if let Some(u) = userinfo {
        out.push_str(u);
        out.push('@');
    }
    out.push_str(&host_lower);
    if let Some(port) = port_opt
        && port != default_port
    {
        out.push(':');
        out.push_str(&port.to_string());
    }
    out.push_str(&normalize_path(path));
    out.push_str(suffix);
    Some(out)
}

fn pairs(value: Option<&Value>) -> Vec<(&Value, &Value)> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(list.len() / 2);
    let mut i = 0;
    while i + 1 < list.len() {
        out.push((&list[i], &list[i + 1]));
        i += 2;
    }
    out
}

fn arc_profile_id(marker: Option<&Value>) -> String {
    marker
        .and_then(|m| m.get("custom"))
        .and_then(|c| c.get("_0"))
        .and_then(|o| o.get("directoryBasename"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(ARC_DEFAULT_PROFILE)
        .to_owned()
}

fn arc_space_title(space: &Value, index: usize) -> String {
    if let Some(title) = space
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return title.to_owned();
    }
    if space.get("id").and_then(Value::as_str) == Some(ARC_DEFAULT_SPACE_ID) {
        "Personal".to_owned()
    } else {
        format!("Space {}", index + 1)
    }
}

fn arc_space_icon(space: &Value) -> Option<String> {
    let icon_type = space.get("customInfo")?.get("iconType")?;
    if let Some(emoji) = non_empty_str(icon_type.get("emoji_v2")) {
        return Some(emoji.to_owned());
    }
    if let Some(code) = icon_type.get("emoji").and_then(Value::as_u64)
        && let Ok(code32) = u32::try_from(code)
        && let Some(ch) = char::from_u32(code32)
    {
        return Some(ch.to_string());
    }
    None
}

fn arc_color(color: &Value) -> Option<[u8; 3]> {
    let obj = color.as_object()?;
    let r = obj.get("red")?.as_f64()?;
    let g = obj.get("green")?.as_f64()?;
    let b = obj.get("blue")?.as_f64()?;
    if let Some(alpha) = obj.get("alpha").and_then(Value::as_f64)
        && alpha <= 0.0
    {
        return None;
    }
    Some([js_round_u8(r), js_round_u8(g), js_round_u8(b)])
}

fn visit_arc_colors<'a>(node: &'a Value, depth: usize, out: &mut Vec<&'a Value>) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    match node {
        Value::Object(map) => {
            if map.contains_key("red") && map.contains_key("green") && map.contains_key("blue") {
                out.push(node);
                return;
            }
            for val in map.values() {
                visit_arc_colors(val, depth + 1, out);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                visit_arc_colors(val, depth + 1, out);
            }
        }
        _ => {}
    }
}

fn arc_space_theme(space: &Value) -> Value {
    let mut colors: Vec<[u8; 3]> = Vec::new();
    let mut intensity: Option<f64> = None;
    let mut noise: Option<f64> = None;
    let mut overlay: Option<&str> = None;

    let style = space
        .get("customInfo")
        .and_then(|v| v.get("windowTheme"))
        .and_then(|v| v.get("background"))
        .and_then(|v| v.get("single"))
        .and_then(|v| v.get("_0"))
        .and_then(|v| v.get("style"))
        .and_then(|v| v.get("color"))
        .and_then(|v| v.get("_0"));

    if let Some(style_obj) = style.and_then(Value::as_object) {
        let mut candidates: Vec<&Value> = Vec::new();
        let mut modifiers: Option<&Value> = None;

        if let Some(single) = style_obj
            .get("blendedSingleColor")
            .and_then(|v| v.get("_0"))
        {
            if let Some(c) = single.get("color") {
                candidates.push(c);
            }
            modifiers = single.get("modifiers");
        } else if let Some(grad) = style_obj.get("blendedGradient").and_then(|v| v.get("_0")) {
            if let Some(base) = grad.get("baseColors").and_then(Value::as_array) {
                candidates.extend(base.iter());
            }
            if let Some(over) = grad.get("overlayColors").and_then(Value::as_array) {
                candidates.extend(over.iter());
            }
            modifiers = grad.get("modifiers");
        } else {
            visit_arc_colors(style.unwrap(), 0, &mut candidates);
        }

        let mut seen: BTreeSet<[u8; 3]> = BTreeSet::new();
        for candidate in candidates {
            if let Some(rgb) = arc_color(candidate)
                && seen.insert(rgb)
                && colors.len() < MAX_SPACE_COLORS
            {
                colors.push(rgb);
            }
        }
        if let Some(mods) = modifiers {
            if let Some(val) = mods.get("intensityFactor").and_then(Value::as_f64) {
                intensity = Some(val);
            }
            if let Some(val) = mods.get("noiseFactor").and_then(Value::as_f64) {
                noise = Some(val);
            }
            if let Some(val) = mods.get("overlay").and_then(Value::as_str)
                && ARC_TEXTURES.contains(&val)
            {
                overlay = Some(val);
            }
        }
    }

    json!({
        "colors": colors,
        "intensity": intensity,
        "noise": noise,
        "overlay": overlay,
    })
}

fn flatten_tabs(items: &[Value], out: &mut Vec<Value>) {
    for item in items {
        if item.get("type").and_then(Value::as_str) == Some("folder") {
            if let Some(children) = item.get("items").and_then(Value::as_array) {
                flatten_tabs(children, out);
            }
        } else {
            out.push(item.clone());
        }
    }
}

fn children_of<'a>(
    parent_id: &str,
    item_order: &[String],
    items: &HashMap<String, &'a Value>,
) -> Vec<&'a Value> {
    let parent = items.get(parent_id).copied();
    let from_ids: Vec<&'a Value> = parent
        .and_then(|p| p.get("childrenIds"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter_map(|id| items.get(id).copied())
                .collect()
        })
        .unwrap_or_default();
    if !from_ids.is_empty() {
        return from_ids;
    }
    item_order
        .iter()
        .filter_map(|id| items.get(id).copied())
        .filter(|item| item.get("parentID").and_then(Value::as_str) == Some(parent_id))
        .collect()
}

fn convert_arc_items(
    parent_id: &str,
    depth: usize,
    item_order: &[String],
    items: &HashMap<String, &Value>,
) -> Vec<Value> {
    if depth > MAX_TREE_DEPTH {
        return Vec::new();
    }
    let mut result = Vec::new();
    for item in children_of(parent_id, item_order, items) {
        let Some(data) = item.get("data").and_then(Value::as_object) else {
            continue;
        };
        if let Some(tab) = data.get("tab").filter(|v| js_truthy(Some(v))) {
            let saved_url = tab.get("savedURL").and_then(Value::as_str);
            if let Some(url) = saved_url.and_then(normalize_import_url) {
                let item_title = non_empty_str(item.get("title"));
                let saved_title = tab.get("savedTitle").and_then(Value::as_str);
                let title = item_title
                    .or_else(|| non_empty_str(tab.get("savedTitle")))
                    .unwrap_or("");
                let mut entry = Map::new();
                entry.insert("type".to_owned(), Value::String("tab".to_owned()));
                entry.insert("url".to_owned(), Value::String(url));
                entry.insert("title".to_owned(), Value::String(title.to_owned()));
                if let Some(t) = item_title
                    && Some(t) != saved_title
                {
                    entry.insert("renamed".to_owned(), Value::Bool(true));
                }
                result.push(Value::Object(entry));
            }
        } else if data.get("list").is_some_and(|v| js_truthy(Some(v))) {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                let folder_items = convert_arc_items(id, depth + 1, item_order, items);
                if !folder_items.is_empty() {
                    let title = non_empty_str(item.get("title")).unwrap_or("");
                    result.push(json!({
                        "type": "folder",
                        "title": title,
                        "items": folder_items,
                    }));
                }
            }
        } else if data.get("splitView").is_some_and(|v| js_truthy(Some(v)))
            && let Some(id) = item.get("id").and_then(Value::as_str)
        {
            result.extend(convert_arc_items(id, depth + 1, item_order, items));
        }
    }
    result
}

/// Converts an Arc `StorableSidebar.json` object into `{ favorites, spaces }`.
pub fn parse_arc_sidebar(sidebar: &Value) -> Value {
    let mut favorites: Vec<Value> = Vec::new();
    let mut spaces: Vec<Value> = Vec::new();

    let containers = sidebar
        .get("sidebar")
        .and_then(|s| s.get("containers"))
        .filter(|v| v.is_array());
    for (kind, container) in pairs(containers) {
        if !js_truthy(kind.get("global")) {
            continue;
        }
        let Some(container_items) = container.get("items").and_then(Value::as_array) else {
            continue;
        };

        let mut item_order: Vec<String> = Vec::new();
        let mut items_ref: HashMap<String, &Value> = HashMap::new();
        let mut idx = 0;
        while idx + 1 < container_items.len() {
            let item = &container_items[idx + 1];
            if item.is_object()
                && let Some(id) = item.get("id").and_then(Value::as_str)
            {
                if !items_ref.contains_key(id) {
                    item_order.push(id.to_owned());
                }
                items_ref.insert(id.to_owned(), item);
            }
            idx += 2;
        }

        for (marker, container_id) in pairs(container.get("topAppsContainerIDs")) {
            if let Some(cid) = container_id.as_str() {
                let profile = arc_profile_id(Some(marker));
                let converted = convert_arc_items(cid, 0, &item_order, &items_ref);
                let mut flat = Vec::new();
                flatten_tabs(&converted, &mut flat);
                for mut fav in flat {
                    if let Some(map) = fav.as_object_mut() {
                        map.insert("profile".to_owned(), Value::String(profile.clone()));
                    }
                    favorites.push(fav);
                }
            }
        }

        for (_, space) in pairs(container.get("spaces")) {
            if !space.is_object() {
                continue;
            }
            let pinned_id = pairs(space.get("containerIDs"))
                .into_iter()
                .find(|(k, _)| k.as_str() == Some("pinned"))
                .and_then(|(_, v)| v.as_str());
            let mut obj = Map::new();
            if let Some(id_val) = space.get("id") {
                obj.insert("id".to_owned(), id_val.clone());
            }
            obj.insert(
                "profile".to_owned(),
                Value::String(arc_profile_id(space.get("profile"))),
            );
            obj.insert(
                "title".to_owned(),
                Value::String(arc_space_title(space, spaces.len())),
            );
            if let Some(icon) = arc_space_icon(space) {
                obj.insert("icon".to_owned(), Value::String(icon));
            }
            obj.insert("theme".to_owned(), arc_space_theme(space));
            let space_items = pinned_id
                .map(|pid| convert_arc_items(pid, 0, &item_order, &items_ref))
                .unwrap_or_default();
            obj.insert("items".to_owned(), Value::Array(space_items));
            spaces.push(Value::Object(obj));
        }
    }

    json!({
        "favorites": favorites,
        "spaces": spaces,
    })
}

/// Filters an Arc import plan to entries belonging to `profile_id`.
pub fn filter_arc_plan(plan: &Value, profile_id: &str) -> Value {
    let matches_profile = |entry: &&Value| {
        entry
            .get("profile")
            .and_then(Value::as_str)
            .unwrap_or(ARC_DEFAULT_PROFILE)
            == profile_id
    };
    let favorites: Vec<Value> = plan
        .get("favorites")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter(matches_profile).cloned().collect())
        .unwrap_or_default();
    let spaces: Vec<Value> = plan
        .get("spaces")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter(matches_profile).cloned().collect())
        .unwrap_or_default();
    json!({
        "favorites": favorites,
        "spaces": spaces,
    })
}

/// Converts an Arc theme descriptor into a Zen gradient space theme object.
pub fn space_theme_from_arc(theme: &Value, is_macos: bool) -> Value {
    let min_opacity = if is_macos { 0.3 } else { 0.25 };
    let max_opacity = 0.8;
    let colors: Vec<[f64; 3]> = theme
        .get("colors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    let a = c.as_array()?;
                    Some([
                        a.first()?.as_f64()?,
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                    ])
                })
                .collect()
        })
        .unwrap_or_default();
    let lightness = colors.first().map_or(0_i64, |[r, g, b]| {
        ((r.max(*g).max(*b) / 255.0) * 100.0).round() as i64
    });
    let gradient_colors: Vec<Value> = colors
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let channels: Vec<Value> = c
                .iter()
                .map(|&v| {
                    if v.fract() == 0.0 {
                        json!(v as i64)
                    } else {
                        json!(v)
                    }
                })
                .collect();
            json!({
                "c": channels,
                "isCustom": false,
                "algorithm": "",
                "isPrimary": index == 0,
                "lightness": lightness,
                "type": "explicit-lightness",
            })
        })
        .collect();

    let opacity = match theme.get("intensity").and_then(Value::as_f64) {
        Some(intensity) => min_opacity + intensity.clamp(0.0, 1.0) * (max_opacity - min_opacity),
        None => 0.5,
    };
    let texture = match theme.get("noise").and_then(Value::as_f64) {
        Some(noise) => (15.0_f64 / 16.0).min((noise.clamp(0.0, 1.0) * 16.0).round() / 16.0),
        None => 0.0,
    };
    let texture_type = theme
        .get("overlay")
        .and_then(Value::as_str)
        .filter(|s| ARC_TEXTURES.contains(s))
        .unwrap_or("grain");

    json!({
        "type": "gradient",
        "gradientColors": gradient_colors,
        "opacity": opacity,
        "texture": texture,
        "textureType": texture_type,
    })
}

fn bookmark_children_to_items(
    children: Option<&Value>,
    depth: usize,
    type_folder: i64,
    type_bookmark: i64,
) -> Vec<Value> {
    if depth > MAX_TREE_DEPTH {
        return Vec::new();
    }
    let Some(list) = children.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for child in list {
        if !js_truthy(Some(child)) {
            continue;
        }
        let child_type = child.get("type").and_then(Value::as_i64);
        if child_type == Some(type_folder) {
            let items = bookmark_children_to_items(
                child.get("children"),
                depth + 1,
                type_folder,
                type_bookmark,
            );
            if !items.is_empty() {
                let title = non_empty_str(child.get("title")).unwrap_or("");
                result.push(json!({
                    "type": "folder",
                    "title": title,
                    "items": items,
                }));
            }
        } else if (child.get("type").is_none() || child_type == Some(type_bookmark))
            && let Some(url) = child
                .get("url")
                .and_then(Value::as_str)
                .and_then(normalize_import_url)
        {
            let title = non_empty_str(child.get("title")).unwrap_or("");
            result.push(json!({
                "type": "tab",
                "url": url,
                "title": title,
            }));
        }
    }
    result
}

/// Converts a `PlacesUtils.bookmarks.insertTree` array into folder import items.
pub fn bookmark_tree_to_items(children: &Value, type_folder: i64, type_bookmark: i64) -> Value {
    let Some(list) = children.as_array() else {
        return Value::Array(Vec::new());
    };
    let mut result = Vec::new();
    for child in list {
        if child.get("type").and_then(Value::as_i64) != Some(type_folder) {
            continue;
        }
        let items =
            bookmark_children_to_items(child.get("children"), 0, type_folder, type_bookmark);
        if !items.is_empty() {
            let title = non_empty_str(child.get("title")).unwrap_or("");
            result.push(json!({
                "type": "folder",
                "title": title,
                "items": items,
            }));
        }
    }
    Value::Array(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_import_url_accepts_web_and_file_and_rejects_others() {
        assert_eq!(
            normalize_import_url(" HTTPS://EXAMPLE.COM:443/a/../b?x=1#h ").as_deref(),
            Some("https://example.com/b?x=1#h")
        );
        assert_eq!(
            normalize_import_url("http://example.com").as_deref(),
            Some("http://example.com/")
        );
        assert_eq!(
            normalize_import_url("ftp://example.com:21/pub").as_deref(),
            Some("ftp://example.com/pub")
        );
        assert_eq!(
            normalize_import_url("file:/tmp/a/../b.html").as_deref(),
            Some("file:///tmp/b.html")
        );
        assert_eq!(normalize_import_url("arc://welcome"), None);
        assert_eq!(normalize_import_url("javascript:void(0)"), None);
        assert_eq!(normalize_import_url("about:blank"), None);
        assert_eq!(normalize_import_url("http://"), None);
        assert_eq!(normalize_import_url("https://bad host/"), None);
    }

    #[test]
    fn arc_sidebar_and_bookmarks_handle_edge_cases() {
        let sidebar = json!({
            "sidebar": {
                "containers": [
                    { "global": {} },
                    {
                        "topAppsContainerIDs": [{ "default": {} }, "top"],
                        "items": [
                            "top", { "id": "top", "childrenIds": ["t0"], "data": {} },
                            "t0", { "id": "t0", "title": "Cal", "data": { "tab": { "savedURL": "https://example.com/cal", "savedTitle": "Calendar" } } },
                            "p1", { "id": "p1", "childrenIds": ["sp"], "data": {} },
                            "sp", { "id": "sp", "childrenIds": ["t1"], "data": { "splitView": {} } },
                            "t1", { "id": "t1", "title": null, "data": { "tab": { "savedURL": "https://example.com", "savedTitle": "Home" } } }
                        ],
                        "spaces": [
                            "s1", {
                                "id": "thebrowser.company.defaultPersonalSpaceID",
                                "customInfo": { "iconType": { "emoji": 0x1F680 } },
                                "containerIDs": ["pinned", "p1"]
                            },
                            "s2", {
                                "profile": { "custom": { "_0": { "directoryBasename": "Work" } } },
                                "customInfo": {},
                                "containerIDs": []
                            }
                        ]
                    },
                    { "littleBrowser": { "_0": "l1" } },
                    { "items": [], "spaces": ["x", { "id": "x" }], "topAppsContainerIDs": [] }
                ]
            }
        });
        let plan = parse_arc_sidebar(&sidebar);
        assert_eq!(plan["favorites"][0]["renamed"], true);
        assert_eq!(plan["favorites"][0]["profile"], "Default");
        assert_eq!(plan["spaces"].as_array().unwrap().len(), 2);
        assert_eq!(plan["spaces"][0]["title"], "Personal");
        assert_eq!(plan["spaces"][0]["icon"], "\u{1F680}");
        assert!(plan["spaces"][0]["theme"]["intensity"].is_null());
        assert!(plan["spaces"][1].get("icon").is_none());
        assert!(plan["spaces"][1].get("id").is_none());
        assert_eq!(plan["spaces"][1]["title"], "Space 2");
        assert_eq!(
            filter_arc_plan(&plan, "Work")["spaces"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        let theme = space_theme_from_arc(
            &json!({ "colors": [[51, 102, 153]], "intensity": 0.5, "noise": 1.0, "overlay": "bad" }),
            true,
        );
        assert_eq!(theme["opacity"], 0.55);
        assert_eq!(theme["texture"], 15.0 / 16.0);
        assert_eq!(theme["textureType"], "grain");

        let bookmarks = bookmark_tree_to_items(
            &json!([
                { "url": "https://example.com/loose", "title": "Loose" },
                { "type": 2, "title": "Docs", "children": [{ "url": "https://example.com/doc", "title": "D" }, { "url": "javascript:alert(1)" }] },
                { "type": 2, "title": "Empty", "children": [] }
            ]),
            2,
            1,
        );
        assert_eq!(bookmarks.as_array().unwrap().len(), 1);
        assert_eq!(bookmarks[0]["items"].as_array().unwrap().len(), 1);
    }
}
