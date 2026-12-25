// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure share URL parsing, schema validation (`share.schema.json`), document
//! hashing, cache pruning, and HTTP error mapping for `ZenShareClient.sys.mjs`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::crypto;

pub const MAX_CACHE_ENTRIES: usize = 200;
const MAX_SCHEMA_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedShare {
    #[serde(rename = "type")]
    pub share_type: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareValidationError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareValidationResult {
    pub valid: bool,
    pub errors: Vec<ShareValidationError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareCacheEntry {
    pub id: Option<String>,
    pub link: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub created_at: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareCachePruneInput {
    pub hash: String,
    pub entry: ShareCacheEntry,
    #[serde(default)]
    pub expires_at_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareCachePrunedEntry {
    pub hash: String,
    pub entry: ShareCacheEntry,
}

struct ParsedOrigin {
    pre_path: String,
    file_path: String,
}

fn parse_http_url(raw: &str) -> Option<ParsedOrigin> {
    let raw = raw.trim();
    let (scheme_raw, rest) = raw.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let path_start = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..path_start];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = if let Some(bracket_end) = authority.find(']') {
        if !authority.starts_with('[') {
            return None;
        }
        let host_part = authority[..=bracket_end].to_ascii_lowercase();
        let after = &authority[bracket_end + 1..];
        let port = if after.is_empty() {
            None
        } else {
            let digits = after.strip_prefix(':')?;
            if digits.is_empty() {
                None
            } else {
                Some(digits.parse::<u16>().ok()?)
            }
        };
        (host_part, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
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
        (authority.to_ascii_lowercase(), None)
    };
    if host.is_empty() {
        return None;
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let pre_path = match port {
        Some(p) if p != default_port => format!("{scheme}://{host}:{p}"),
        _ => format!("{scheme}://{host}"),
    };
    let tail = &rest[path_start..];
    let file_path = if tail.is_empty() {
        "/".to_owned()
    } else if tail.starts_with('/') {
        tail.to_owned()
    } else {
        format!("/{tail}")
    };
    Some(ParsedOrigin {
        pre_path,
        file_path,
    })
}

fn is_share_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 19 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 4 | 9 | 14) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_alphanumeric() {
            return false;
        }
    }
    true
}

/// Parses a public share page URL on the configured `base_url`.
pub fn parse_share_url(spec: &str, base_url: &str) -> Option<ParsedShare> {
    let uri = parse_http_url(spec)?;
    let base = parse_http_url(base_url)?;
    if uri.pre_path != base.pre_path {
        return None;
    }
    let path_only = uri
        .file_path
        .split(['?', '#'])
        .next()
        .unwrap_or(&uri.file_path);
    let trimmed = path_only.strip_prefix('/')?;
    let trimmed = trimmed.strip_suffix('/').unwrap_or(trimmed);
    let (slug, id) = trimmed.split_once('/')?;
    if id.contains('/') || !is_share_id(id) {
        return None;
    }
    let share_type = match slug {
        "space" => "space",
        "folder" => "folder",
        "split-view" | "split" => "split-view",
        "boost" => "boost",
        _ => return None,
    };
    Some(ParsedShare {
        share_type: share_type.to_owned(),
        id: id.to_ascii_uppercase(),
    })
}

/// Hashes a share document (with `name` folded in) using canonical JSON + SHA-256 hex.
pub fn hash_share_document(doc: &Value, name: Option<&str>) -> String {
    let mut map = match doc {
        Value::Object(obj) => obj.clone(),
        _ => Map::new(),
    };
    map.insert(
        "name".to_owned(),
        Value::String(name.unwrap_or("").to_owned()),
    );
    let canonical = crypto::canonical_json(&Value::Object(map));
    crypto::hex_lower(&crypto::sha256(canonical.as_bytes()))
}

/// Drops expired links and returns up to `MAX_CACHE_ENTRIES` newest cache entries.
pub fn prune_share_cache(
    entries: &[ShareCachePruneInput],
    now_ms: f64,
) -> Vec<ShareCachePrunedEntry> {
    let mut kept: Vec<&ShareCachePruneInput> = entries
        .iter()
        .filter(|item| match item.entry.expires_at.as_deref() {
            None | Some("") => true,
            Some(_) => item
                .expires_at_ms
                .is_some_and(|exp| exp.is_finite() && exp > now_ms),
        })
        .collect();
    kept.sort_by(|a, b| b.entry.created_at.total_cmp(&a.entry.created_at));
    kept.truncate(MAX_CACHE_ENTRIES);
    kept.into_iter()
        .map(|item| ShareCachePrunedEntry {
            hash: item.hash.clone(),
            entry: item.entry.clone(),
        })
        .collect()
}

pub fn http_error_code(status: u16) -> &'static str {
    match status {
        401 | 403 => "auth",
        404 => "not-found",
        413 => "too-large",
        429 => "rate-limited",
        400 | 422 => "invalid-document",
        _ => "server",
    }
}

fn push_err(errors: &mut Vec<ShareValidationError>, path: &str, message: impl Into<String>) {
    errors.push(ShareValidationError {
        path: path.to_owned(),
        message: message.into(),
    });
}

fn reject_extra_keys(
    obj: &Map<String, Value>,
    allowed: &[&str],
    path: &str,
    errors: &mut Vec<ShareValidationError>,
) {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            push_err(errors, path, format!("unexpected property '{key}'"));
        }
    }
}

fn require_string(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
    errors: &mut Vec<ShareValidationError>,
) {
    match obj.get(key) {
        Some(Value::String(_)) => {}
        Some(_) => push_err(errors, &format!("{path}.{key}"), "expected string"),
        None => push_err(errors, path, format!("missing required property '{key}'")),
    }
}

fn optional_string(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
    errors: &mut Vec<ShareValidationError>,
) {
    if let Some(value) = obj.get(key)
        && !value.is_string()
    {
        push_err(errors, &format!("{path}.{key}"), "expected string");
    }
}

fn optional_bool(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
    errors: &mut Vec<ShareValidationError>,
) {
    if let Some(value) = obj.get(key)
        && !value.is_boolean()
    {
        push_err(errors, &format!("{path}.{key}"), "expected boolean");
    }
}

fn is_valid_http_tab_url(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    if url
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b.is_ascii_control())
    {
        return false;
    }
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    !rest[..host_end].is_empty()
}

fn validate_tab(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected tab object");
        return;
    };
    reject_extra_keys(
        obj,
        &["type", "url", "label", "image", "isPinned"],
        path,
        errors,
    );
    if obj.get("type").and_then(Value::as_str) != Some("tab") {
        push_err(errors, &format!("{path}.type"), "expected 'tab'");
    }
    match obj.get("url") {
        Some(Value::String(url)) if is_valid_http_tab_url(url) => {}
        Some(Value::String(_)) => {
            push_err(errors, &format!("{path}.url"), "expected http(s) URI");
        }
        Some(_) => push_err(errors, &format!("{path}.url"), "expected string"),
        None => push_err(errors, path, "missing required property 'url'"),
    }
    optional_string(obj, "label", path, errors);
    optional_string(obj, "image", path, errors);
    optional_bool(obj, "isPinned", path, errors);
}

fn validate_split_view(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected splitView object");
        return;
    };
    reject_extra_keys(obj, &["type", "tabs"], path, errors);
    if obj.get("type").and_then(Value::as_str) != Some("splitView") {
        push_err(errors, &format!("{path}.type"), "expected 'splitView'");
    }
    match obj.get("tabs") {
        Some(Value::Array(tabs)) => {
            if !(2..=4).contains(&tabs.len()) {
                push_err(
                    errors,
                    &format!("{path}.tabs"),
                    "splitView requires between 2 and 4 tabs",
                );
            }
            for (i, tab) in tabs.iter().enumerate() {
                validate_tab(tab, &format!("{path}.tabs[{i}]"), errors);
            }
        }
        Some(_) => push_err(errors, &format!("{path}.tabs"), "expected array"),
        None => push_err(errors, path, "missing required property 'tabs'"),
    }
}

fn validate_gradient_color(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected gradientColor object");
        return;
    };
    reject_extra_keys(
        obj,
        &[
            "c",
            "isCustom",
            "algorithm",
            "isPrimary",
            "lightness",
            "position",
            "type",
        ],
        path,
        errors,
    );
    match obj.get("c") {
        Some(Value::Array(arr)) if arr.len() == 3 && arr.iter().all(|v| v.is_number()) => {}
        Some(_) => push_err(errors, &format!("{path}.c"), "expected array of 3 numbers"),
        None => push_err(errors, path, "missing required property 'c'"),
    }
    require_string(obj, "type", path, errors);
    optional_bool(obj, "isCustom", path, errors);
    optional_string(obj, "algorithm", path, errors);
    optional_bool(obj, "isPrimary", path, errors);
    optional_string(obj, "lightness", path, errors);
    if let Some(position) = obj.get("position") {
        let Some(pos_obj) = position.as_object() else {
            push_err(errors, &format!("{path}.position"), "expected object");
            return;
        };
        reject_extra_keys(pos_obj, &["x", "y"], &format!("{path}.position"), errors);
        for axis in ["x", "y"] {
            match pos_obj.get(axis) {
                Some(v) if v.is_number() => {}
                Some(_) => {
                    push_err(
                        errors,
                        &format!("{path}.position.{axis}"),
                        "expected number",
                    );
                }
                None => push_err(
                    errors,
                    &format!("{path}.position"),
                    format!("missing required property '{axis}'"),
                ),
            }
        }
    }
}

fn validate_theme(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected theme object");
        return;
    };
    reject_extra_keys(obj, &["type", "gradientColors"], path, errors);
    if obj.get("type").and_then(Value::as_str) != Some("gradient") {
        push_err(errors, &format!("{path}.type"), "expected 'gradient'");
    }
    match obj.get("gradientColors") {
        Some(Value::Array(colors)) => {
            if colors.is_empty() {
                push_err(
                    errors,
                    &format!("{path}.gradientColors"),
                    "expected at least 1 gradient color",
                );
            }
            for (i, color) in colors.iter().enumerate() {
                validate_gradient_color(color, &format!("{path}.gradientColors[{i}]"), errors);
            }
        }
        Some(_) => push_err(errors, &format!("{path}.gradientColors"), "expected array"),
        None => push_err(errors, path, "missing required property 'gradientColors'"),
    }
}

fn validate_item(value: &Value, path: &str, depth: usize, errors: &mut Vec<ShareValidationError>) {
    if depth > MAX_SCHEMA_DEPTH {
        push_err(errors, path, "maximum nesting depth exceeded");
        return;
    }
    match value
        .as_object()
        .and_then(|o| o.get("type"))
        .and_then(Value::as_str)
    {
        Some("tab") => validate_tab(value, path, errors),
        Some("folder") => validate_folder(value, path, depth + 1, errors),
        Some("splitView") => validate_split_view(value, path, errors),
        _ => push_err(
            errors,
            path,
            "expected item with type 'tab', 'folder', or 'splitView'",
        ),
    }
}

fn validate_folder(
    value: &Value,
    path: &str,
    depth: usize,
    errors: &mut Vec<ShareValidationError>,
) {
    if depth > MAX_SCHEMA_DEPTH {
        push_err(errors, path, "maximum nesting depth exceeded");
        return;
    }
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected folder object");
        return;
    };
    reject_extra_keys(obj, &["type", "name", "icon", "items"], path, errors);
    if obj.get("type").and_then(Value::as_str) != Some("folder") {
        push_err(errors, &format!("{path}.type"), "expected 'folder'");
    }
    require_string(obj, "name", path, errors);
    optional_string(obj, "icon", path, errors);
    match obj.get("items") {
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                validate_item(item, &format!("{path}.items[{i}]"), depth + 1, errors);
            }
        }
        Some(_) => push_err(errors, &format!("{path}.items"), "expected array"),
        None => push_err(errors, path, "missing required property 'items'"),
    }
}

fn validate_space(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected space object");
        return;
    };
    reject_extra_keys(obj, &["type", "name", "theme", "items"], path, errors);
    if obj.get("type").and_then(Value::as_str) != Some("space") {
        push_err(errors, &format!("{path}.type"), "expected 'space'");
    }
    require_string(obj, "name", path, errors);
    if let Some(theme) = obj.get("theme") {
        validate_theme(theme, &format!("{path}.theme"), errors);
    }
    match obj.get("items") {
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                validate_item(item, &format!("{path}.items[{i}]"), 1, errors);
            }
        }
        Some(_) => push_err(errors, &format!("{path}.items"), "expected array"),
        None => push_err(errors, path, "missing required property 'items'"),
    }
}

fn validate_boost(value: &Value, path: &str, errors: &mut Vec<ShareValidationError>) {
    let Some(obj) = value.as_object() else {
        push_err(errors, path, "expected boost object");
        return;
    };
    reject_extra_keys(
        obj,
        &[
            "type",
            "name",
            "domain",
            "author",
            "icon",
            "preview",
            "signature",
            "boostData",
        ],
        path,
        errors,
    );
    if obj.get("type").and_then(Value::as_str) != Some("boost") {
        push_err(errors, &format!("{path}.type"), "expected 'boost'");
    }
    require_string(obj, "name", path, errors);
    require_string(obj, "domain", path, errors);
    optional_string(obj, "author", path, errors);
    optional_string(obj, "icon", path, errors);
    optional_string(obj, "preview", path, errors);
    if let Some(sig) = obj.get("signature") {
        let Some(sig_obj) = sig.as_object() else {
            push_err(errors, &format!("{path}.signature"), "expected object");
            return;
        };
        reject_extra_keys(
            sig_obj,
            &["viewBox", "paths"],
            &format!("{path}.signature"),
            errors,
        );
        require_string(sig_obj, "viewBox", &format!("{path}.signature"), errors);
        match sig_obj.get("paths") {
            Some(Value::Array(paths)) if paths.iter().all(Value::is_string) => {}
            Some(_) => push_err(
                errors,
                &format!("{path}.signature.paths"),
                "expected array of strings",
            ),
            None => push_err(
                errors,
                &format!("{path}.signature"),
                "missing required property 'paths'",
            ),
        }
    }
    match obj.get("boostData") {
        Some(Value::Object(_)) => {}
        Some(_) => push_err(errors, &format!("{path}.boostData"), "expected object"),
        None => push_err(errors, path, "missing required property 'boostData'"),
    }
}

/// Strictly validates a share document against `src/zen/share/share.schema.json`.
pub fn validate_share_document(doc: &Value) -> ShareValidationResult {
    let mut errors = Vec::new();
    let Some(obj) = doc.as_object() else {
        push_err(&mut errors, "$", "expected object");
        return ShareValidationResult {
            valid: false,
            errors,
        };
    };
    reject_extra_keys(obj, &["version", "shared"], "$", &mut errors);
    optional_string(obj, "version", "$", &mut errors);
    match obj.get("shared") {
        Some(shared) => match shared
            .as_object()
            .and_then(|s| s.get("type"))
            .and_then(Value::as_str)
        {
            Some("space") => validate_space(shared, "$.shared", &mut errors),
            Some("folder") => validate_folder(shared, "$.shared", 1, &mut errors),
            Some("splitView") => validate_split_view(shared, "$.shared", &mut errors),
            Some("boost") => validate_boost(shared, "$.shared", &mut errors),
            _ => push_err(
                &mut errors,
                "$.shared",
                "expected object with type 'space', 'folder', 'splitView', or 'boost'",
            ),
        },
        None => push_err(&mut errors, "$", "missing required property 'shared'"),
    }
    ShareValidationResult {
        valid: errors.is_empty(),
        errors,
    }
}

/// Checks `^https?://` case-insensitively.
pub fn is_shareable_url(url: &str) -> bool {
    url.len() >= 7
        && (url[..7].eq_ignore_ascii_case("http://")
            || (url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://")))
}

/// Checks `^(data:|chrome:)`.
pub fn is_shareable_icon(icon: &str) -> bool {
    icon.starts_with("data:") || icon.starts_with("chrome:")
}

/// Checks `^chrome://`.
pub fn is_folder_icon(icon: &str) -> bool {
    icon.starts_with("chrome://")
}

/// Unwraps `moz-remote-image:` `?url=` if present, then keeps only `data:` / `chrome:` icons.
pub fn serialize_share_icon(raw_icon: Option<&str>) -> String {
    let Some(raw) = raw_icon else {
        return String::new();
    };
    let resolved = if raw.starts_with("moz-remote-image:") {
        match crate::sync::extract_query_param(raw, "url") {
            Some(url) => url,
            None => return String::new(),
        }
    } else {
        raw.to_owned()
    };
    if is_shareable_icon(&resolved) {
        resolved
    } else {
        String::new()
    }
}

/// Parses `#rgb`, `#rrggbb`, or the first 3 numeric runs in a CSS color string.
pub fn parse_css_color(value: &str) -> Option<[f64; 3]> {
    let trimmed = value.trim();
    if let Some(hex) = trimmed.strip_prefix('#')
        && (hex.len() == 3 || hex.len() == 6)
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let full = if hex.len() == 3 {
            let mut expanded = String::with_capacity(6);
            for ch in hex.chars() {
                expanded.push(ch);
                expanded.push(ch);
            }
            expanded
        } else {
            hex.to_owned()
        };
        let r = u8::from_str_radix(&full[0..2], 16).ok()? as f64;
        let g = u8::from_str_radix(&full[2..4], 16).ok()? as f64;
        let b = u8::from_str_radix(&full[4..6], 16).ok()? as f64;
        return Some([r, g, b]);
    }

    let bytes = value.as_bytes();
    let mut nums = Vec::with_capacity(3);
    let mut i = 0;
    while i < bytes.len() && nums.len() < 3 {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        if let Ok(n) = value[start..i].parse::<f64>()
            && n.is_finite()
        {
            nums.push(n);
        }
    }
    (nums.len() == 3).then(|| [nums[0], nums[1], nums[2]])
}

fn json_number_to_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        _ => None,
    }
}

fn js_stringify_scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => value.to_string(),
    }
}

fn serialize_gradient_color(color: &Value) -> Option<Value> {
    let obj = color.as_object()?;
    let c_val = obj.get("c")?;
    let c = match c_val {
        Value::String(s) => parse_css_color(s)?,
        Value::Array(arr) => {
            if arr.len() < 3 {
                return None;
            }
            let r = json_number_to_f64(&arr[0])?;
            let g = json_number_to_f64(&arr[1])?;
            let b = json_number_to_f64(&arr[2])?;
            [r, g, b]
        }
        _ => return None,
    };
    let color_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
    let c_json: Vec<Value> = c
        .into_iter()
        .map(|n| {
            if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
                serde_json::json!(n as i64)
            } else {
                serde_json::json!(n)
            }
        })
        .collect();
    let mut out = Map::new();
    out.insert("c".to_owned(), Value::Array(c_json));
    out.insert("type".to_owned(), Value::String(color_type.to_owned()));
    if let Some(Value::Bool(v)) = obj.get("isCustom") {
        out.insert("isCustom".to_owned(), Value::Bool(*v));
    }
    if let Some(Value::Bool(v)) = obj.get("isPrimary") {
        out.insert("isPrimary".to_owned(), Value::Bool(*v));
    }
    if let Some(Value::String(v)) = obj.get("algorithm") {
        out.insert("algorithm".to_owned(), Value::String(v.clone()));
    }
    if let Some(lightness) = obj.get("lightness")
        && !lightness.is_null()
    {
        out.insert(
            "lightness".to_owned(),
            Value::String(js_stringify_scalar(lightness)),
        );
    }
    if let Some(pos) = obj.get("position").and_then(Value::as_object)
        && let (Some(x), Some(y)) = (
            pos.get("x")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite()),
            pos.get("y")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite()),
        )
    {
        let mut p = Map::new();
        p.insert("x".to_owned(), serde_json::json!(x));
        p.insert("y".to_owned(), serde_json::json!(y));
        out.insert("position".to_owned(), Value::Object(p));
    }
    Some(Value::Object(out))
}

/// Serializes a workspace gradient theme for sharing, stripping `opacity` and `texture`.
pub fn serialize_theme(theme: &Value) -> Option<Value> {
    let obj = theme.as_object()?;
    if obj.get("type").and_then(Value::as_str) != Some("gradient") {
        return None;
    }
    let colors = obj.get("gradientColors")?.as_array()?;
    let serialized: Vec<Value> = colors.iter().filter_map(serialize_gradient_color).collect();
    if serialized.is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "type": "gradient",
        "gradientColors": serialized,
    }))
}

pub fn create_error_description(code: Option<&str>) -> &'static str {
    match code {
        Some("auth") => "zen-share-error-auth-description",
        Some("too-large") => "zen-share-error-too-large-description",
        Some("rate-limited") => "zen-share-error-rate-limited-description",
        Some("network") => "zen-share-error-network-description",
        Some("empty") => "zen-share-error-empty-description",
        _ => "zen-share-error-server-description",
    }
}

pub fn import_error_description(code: Option<&str>) -> &'static str {
    match code {
        Some("not-found") => "zen-share-import-error-dead-description",
        Some("invalid-document") => "zen-share-import-error-invalid-description",
        _ => "zen-share-error-network-description",
    }
}

#[cfg(test)]
mod manager_tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn serializes_theme_colors_icons_and_error_descriptions() {
        assert!(is_shareable_url("https://example.com/"));
        assert!(is_shareable_url("HTTP://example.com/"));
        assert!(!is_shareable_url("about:preferences"));
        assert!(is_shareable_icon("data:image/png;base64,abc"));
        assert!(is_shareable_icon("chrome://browser/skin/icon.svg"));
        assert!(!is_shareable_icon("https://evil.example/icon.png"));
        assert!(is_folder_icon("chrome://browser/skin/folder.svg"));
        assert!(!is_folder_icon("data:image/svg+xml,<svg/>"));

        assert_eq!(
            serialize_share_icon(Some(
                "moz-remote-image:1?url=data%3Aimage%2Fsvg%2Bxml%3B%3Csvg%2F%3E&pid=2"
            )),
            "data:image/svg+xml;<svg/>"
        );
        assert_eq!(
            serialize_share_icon(Some("moz-remote-image:1?url=https%3A%2F%2Fevil.example")),
            ""
        );

        assert_eq!(parse_css_color("#102030"), Some([16.0, 32.0, 48.0]));
        assert_eq!(parse_css_color(" #abc "), Some([170.0, 187.0, 204.0]));
        assert_eq!(parse_css_color("rgb(12, 34, 56)"), Some([12.0, 34.0, 56.0]));
        assert_eq!(parse_css_color("color-mix(in srgb, red, blue)"), None);

        let theme = json!({
            "type": "gradient",
            "opacity": 0.7,
            "texture": 0.3,
            "gradientColors": [
                { "c": [10, 20, 30], "type": "explicit", "isPrimary": true, "lightness": 50 },
                { "c": "#102030", "isCustom": true, "type": "custom" },
                { "c": "color-mix(in srgb, red, blue)", "isCustom": true, "type": "custom" }
            ]
        });
        let out = serialize_theme(&theme).unwrap();
        assert!(out.get("opacity").is_none());
        assert!(out.get("texture").is_none());
        let colors = out["gradientColors"].as_array().unwrap();
        assert_eq!(colors.len(), 2);
        assert_eq!(colors[0]["lightness"], "50");
        assert_eq!(colors[1]["c"], json!([16, 32, 48]));
        let doc = json!({ "version": "1", "shared": { "type": "space", "name": "S", "items": [], "theme": out } });
        assert!(validate_share_document(&doc).valid);

        assert_eq!(
            create_error_description(Some("auth")),
            "zen-share-error-auth-description"
        );
        assert_eq!(
            create_error_description(Some("empty")),
            "zen-share-error-empty-description"
        );
        assert_eq!(
            create_error_description(Some("weird")),
            "zen-share-error-server-description"
        );
        assert_eq!(
            import_error_description(Some("not-found")),
            "zen-share-import-error-dead-description"
        );
        assert_eq!(
            import_error_description(Some("invalid-document")),
            "zen-share-import-error-invalid-description"
        );
        assert_eq!(
            import_error_description(None),
            "zen-share-error-network-description"
        );
    }
}
