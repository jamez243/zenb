// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Spaces Sync icon normalization, canonical JSON, record digests, and
//! outgoing diff calculation from `src/zen/sync/ZenSpacesSyncModel.sys.mjs`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::crypto;

const LOCAL_ICON_PROTOCOLS: &[&str] = &["data:", "chrome:", "about:", "resource:"];

fn decode_form_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &bytes[i + 1..i + 3];
                if let (Some(hi), Some(lo)) = (hex_val(hex[0]), hex_val(hex[1])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_query_param(url: &str, name: &str) -> Option<String> {
    let after_q = url.split_once('?')?.1;
    let query = after_q.split('#').next().unwrap_or(after_q);
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k_raw, v_raw) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_form_component(k_raw) == name {
            return Some(decode_form_component(v_raw));
        }
    }
    None
}

/// Normalizes a tab icon URL for Spaces Sync, unwrapping `moz-remote-image:`.
pub fn syncable_icon_url(icon: Option<&str>) -> String {
    let Some(raw) = icon else {
        return String::new();
    };
    if raw.is_empty() {
        return String::new();
    }
    let resolved = if raw.starts_with("moz-remote-image:") {
        match extract_query_param(raw, "url") {
            Some(url) if !url.is_empty() => url,
            _ => return String::new(),
        }
    } else {
        raw.to_owned()
    };
    if LOCAL_ICON_PROTOCOLS
        .iter()
        .any(|prefix| resolved.starts_with(prefix))
    {
        resolved
    } else {
        String::new()
    }
}

pub fn canonical_json_str(value: &Value) -> String {
    crypto::canonical_json(value)
}

/// Base64 SHA-256 digest of `canonicalJSON({ kind, data })`.
pub fn record_digest(kind: &str, data: &Value) -> String {
    let envelope = json!({
        "kind": kind,
        "data": data,
    });
    let canonical = crypto::canonical_json(&envelope);
    crypto::base64_standard(&crypto::sha256(canonical.as_bytes()))
}

/// Computes IDs that differ from `uploaded`, skipping `pending` deletions and
/// IDs applied in the current projection skew window (`applied_at_stamp`).
pub fn compute_changed_ids(
    uploaded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    pending: &[String],
    applied_at_stamp: &[String],
) -> Vec<String> {
    let pending_set: BTreeSet<&str> = pending.iter().map(String::as_str).collect();
    let applied_set: BTreeSet<&str> = applied_at_stamp.iter().map(String::as_str).collect();

    let mut changed = Vec::new();
    for (id, digest) in current {
        if uploaded.get(id) != Some(digest) && !applied_set.contains(id.as_str()) {
            changed.push(id.clone());
        }
    }
    for id in uploaded.keys() {
        if !current.contains_key(id)
            && !pending_set.contains(id.as_str())
            && !applied_set.contains(id.as_str())
        {
            changed.push(id.clone());
        }
    }
    changed
}

pub fn has_pending_changes(
    uploaded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    pending: &[String],
    applied_at_stamp: &[String],
) -> bool {
    !compute_changed_ids(uploaded, current, pending, applied_at_stamp).is_empty()
}
