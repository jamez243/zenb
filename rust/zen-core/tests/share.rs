// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use serde_json::json;
use zen_core::crypto::{base64_standard, canonical_json, hex_lower, sha256};
use zen_core::share::{
    MAX_CACHE_ENTRIES, ShareCacheEntry, ShareCachePruneInput, hash_share_document, http_error_code,
    parse_share_url, prune_share_cache, validate_share_document,
};

#[test]
fn sha256_and_canonical_json_match_standard_vectors() {
    assert_eq!(
        hex_lower(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex_lower(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        base64_standard(&sha256(b"abc")),
        "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="
    );
    // Array-index keys precede non-index keys in numeric ascending order (ECMAScript).
    let val = json!({ "b": 1, "10": 2, "2": 3, "a": 4, "01": 5 });
    assert_eq!(canonical_json(&val), r#"{"2":3,"10":2,"01":5,"a":4,"b":1}"#);
}

#[test]
fn parses_share_urls_and_rejects_invalid_ones() {
    let base = "https://example.com";
    let id = "AAAA-BBBB-CCCC-DDDD";
    for (slug, expected_type) in [
        ("space", "space"),
        ("folder", "folder"),
        ("split-view", "split-view"),
        ("split", "split-view"),
        ("boost", "boost"),
    ] {
        let parsed = parse_share_url(&format!("{base}/{slug}/{id}"), base).unwrap();
        assert_eq!(parsed.share_type, expected_type);
        assert_eq!(parsed.id, id);
    }
    assert_eq!(
        parse_share_url(&format!("{base}/space/aaaa-bbbb-cccc-dddd/"), base)
            .unwrap()
            .id,
        id
    );
    assert!(parse_share_url(&format!("{base}:443/space/{id}?utm=x#frag"), base).is_some());
    for bad in [
        format!("https://other.example/{}/{}", "space", id),
        format!("{base}/space/aRO9GBjhTOTZ"),
        format!("{base}/space/AAAA-BBBB-CCCC"),
        format!("{base}/nonsense/{id}"),
        format!("{base}/space/{id}/extra"),
        format!("{base}/space/"),
        "not a url".to_owned(),
    ] {
        assert!(parse_share_url(&bad, base).is_none(), "{bad}");
    }
}

#[test]
fn validates_share_documents_and_rejects_dangerous_schemes() {
    for url in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "chrome://browser/content/browser.xhtml",
        "resource://gre/modules/Services.sys.mjs",
        "data:text/html,<script>alert(1)</script>",
        "about:config",
        "JaVaScRiPt:alert(1)",
        "  javascript:alert(1)",
    ] {
        let doc = json!({
            "version": "1",
            "shared": {
                "type": "splitView",
                "tabs": [
                    { "type": "tab", "url": url, "label": "Hostile" },
                    { "type": "tab", "url": "https://example.com/ok", "label": "Benign" }
                ]
            }
        });
        assert!(!validate_share_document(&doc).valid, "{url}");
    }

    let ok_split = json!({
        "version": "1",
        "shared": {
            "type": "splitView",
            "tabs": [
                { "type": "tab", "url": "https://example.com/a" },
                { "type": "tab", "url": "http://example.com/b" }
            ]
        }
    });
    assert!(validate_share_document(&ok_split).valid);

    let extra_prop = json!({
        "version": "1",
        "shared": { "type": "space", "name": "x", "items": [], "extra": true }
    });
    assert!(!validate_share_document(&extra_prop).valid);

    let boost_doc = json!({
        "version": "1",
        "shared": {
            "type": "boost",
            "name": "B",
            "domain": "example.com",
            "signature": { "viewBox": "0 0 100 50", "paths": ["M1 1 L2 2"] },
            "boostData": {}
        }
    });
    assert!(validate_share_document(&boost_doc).valid);
    assert_eq!(
        hash_share_document(&json!({ "b": 1, "a": 2 }), Some("Alice")),
        hash_share_document(&json!({ "a": 2, "b": 1 }), Some("Alice"))
    );
}

#[test]
fn prunes_cache_and_maps_http_status_codes() {
    assert_eq!(http_error_code(401), "auth");
    assert_eq!(http_error_code(403), "auth");
    assert_eq!(http_error_code(404), "not-found");
    assert_eq!(http_error_code(413), "too-large");
    assert_eq!(http_error_code(429), "rate-limited");
    assert_eq!(http_error_code(400), "invalid-document");
    assert_eq!(http_error_code(422), "invalid-document");
    assert_eq!(http_error_code(500), "server");

    let mut entries = vec![ShareCachePruneInput {
        hash: "expired".into(),
        entry: ShareCacheEntry {
            id: Some("1".into()),
            link: Some("https://example.com/space/1".into()),
            expires_at: Some("2020-01-01T00:00:00Z".into()),
            created_at: 999_999.0,
        },
        expires_at_ms: Some(100.0),
    }];
    for i in 0..(MAX_CACHE_ENTRIES + 5) {
        entries.push(ShareCachePruneInput {
            hash: format!("k-{i}"),
            entry: ShareCacheEntry {
                id: Some(format!("{i}")),
                link: Some(format!("https://example.com/space/{i}")),
                expires_at: None,
                created_at: i as f64,
            },
            expires_at_ms: None,
        });
    }
    let pruned = prune_share_cache(&entries, 500.0);
    assert_eq!(pruned.len(), MAX_CACHE_ENTRIES);
    assert_eq!(pruned[0].hash, format!("k-{}", MAX_CACHE_ENTRIES + 4));
    assert!(pruned.iter().all(|p| p.hash != "expired"));
}
