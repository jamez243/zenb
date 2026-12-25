// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::collections::BTreeMap;

use serde_json::json;
use zen_core::sync::{
    canonical_json_str, compute_changed_ids, has_pending_changes, record_digest, syncable_icon_url,
};

#[test]
fn normalizes_syncable_icon_urls() {
    assert_eq!(syncable_icon_url(None), "");
    assert_eq!(syncable_icon_url(Some("")), "");
    assert_eq!(syncable_icon_url(Some("https://example.com/fav.ico")), "");
    assert_eq!(
        syncable_icon_url(Some("chrome://browser/skin/zen.svg")),
        "chrome://browser/skin/zen.svg"
    );
    assert_eq!(
        syncable_icon_url(Some(
            "moz-remote-image:1?url=data%3Aimage%2Fsvg%2Bxml%3Butf8%2C%3Csvg%2F%3E&pid=4"
        )),
        "data:image/svg+xml;utf8,<svg/>"
    );
    assert_eq!(
        syncable_icon_url(Some("moz-remote-image:1?url=https%3A%2F%2Fevil.example")),
        ""
    );
}

#[test]
fn canonical_json_and_record_digest_are_deterministic() {
    let a = json!({ "z": 1, "a": { "d": true, "c": null } });
    let b = json!({ "a": { "c": null, "d": true }, "z": 1 });
    assert_eq!(canonical_json_str(&a), canonical_json_str(&b));
    assert_eq!(record_digest("tab", &a), record_digest("tab", &b));
    assert_ne!(record_digest("tab", &a), record_digest("folder", &a));
    assert_eq!(record_digest("tab", &a).len(), 44);
}

#[test]
fn computes_sync_diff_skipping_pending_and_applied_stamp() {
    let uploaded = BTreeMap::from([
        ("same".to_owned(), "d1".to_owned()),
        ("mod".to_owned(), "old".to_owned()),
        ("del".to_owned(), "d2".to_owned()),
        ("held".to_owned(), "d3".to_owned()),
        ("skew-del".to_owned(), "d4".to_owned()),
    ]);
    let current = BTreeMap::from([
        ("same".to_owned(), "d1".to_owned()),
        ("mod".to_owned(), "new".to_owned()),
        ("add".to_owned(), "d5".to_owned()),
        ("skew-add".to_owned(), "d6".to_owned()),
    ]);
    let pending = vec!["held".to_owned()];
    let applied = vec!["skew-del".to_owned(), "skew-add".to_owned()];
    let changed = compute_changed_ids(&uploaded, &current, &pending, &applied);
    assert_eq!(changed, vec!["add", "mod", "del"]);
    assert!(has_pending_changes(&uploaded, &current, &pending, &applied));
    assert!(!has_pending_changes(&uploaded, &uploaded, &[], &[]));
}
