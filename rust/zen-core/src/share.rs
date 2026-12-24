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
