// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Remote settings dump filter mirroring `scripts/update_service_dumps.py`.

use std::error::Error;

use serde_json::{Map, Value};

/// Removes `//` line comments outside JSON string literals.
pub fn strip_json_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut escape = false;

    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
        } else if ch == '/' && chars.peek() == Some(&'/') {
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn parse_json_with_comments(input: &str) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&strip_json_comments(input))?)
}

fn matches_removal(identifier: &str, remove_ids: &[&str]) -> bool {
    remove_ids.iter().any(|rid| {
        if let Some(prefix) = rid.strip_suffix('*') {
            identifier.starts_with(prefix)
        } else {
            identifier == *rid
        }
    })
}

pub fn merge_dumps(original: &Value, updates: &Value) -> Result<Value, Box<dyn Error>> {
    let orig_obj = original
        .as_object()
        .ok_or("original dump must be a JSON object")?;
    let remove_ids: Vec<&str> = updates
        .get("remove")
        .and_then(|r| r.get("identifiers"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let merged_data: Vec<Value> = orig_obj
        .get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|entry| {
                    let id = entry
                        .get("identifier")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    !matches_removal(id, &remove_ids)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    let mut out = Map::new();
    out.insert("data".to_owned(), Value::Array(merged_data));
    for (k, v) in orig_obj {
        if k != "data" {
            out.insert(k.clone(), v.clone());
        }
    }
    if let Some(ts) = updates.get("timestamp") {
        out.insert("timestamp".to_owned(), ts.clone());
    } else if !out.contains_key("timestamp") {
        out.insert("timestamp".to_owned(), Value::Null);
    }
    Ok(Value::Object(out))
}
