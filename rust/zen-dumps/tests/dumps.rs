// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::fs;
use std::path::Path;

use serde_json::json;

#[test]
fn parses_repo_search_config_and_filters_entries() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = fs::read_to_string(repo_root.join("configs/dumps/search-config-v2.json")).unwrap();
    let updates = zen_dumps::parse_json_with_comments(&raw).unwrap();

    let original = json!({
        "data": [
            { "identifier": "google", "note": "https://example.com//keep" },
            { "identifier": "perplexity" },
            { "identifier": "wikipedia" },
            { "identifier": "wikipedia-fr" },
            { "identifier": "ebay" },
            { "identifier": "ebay-de" },
            { "identifier": "ddg" }
        ],
        "timestamp": 1234
    });

    let merged = zen_dumps::merge_dumps(&original, &updates).unwrap();
    let ids: Vec<&str> = merged["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["identifier"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["google", "ddg"]);
    assert_eq!(merged["timestamp"], 1234);

    let with_ts = zen_dumps::merge_dumps(
        &original,
        &json!({ "remove": { "identifiers": ["perplexity"] }, "timestamp": 9999 }),
    )
    .unwrap();
    assert_eq!(with_ts["timestamp"], 9999);
}

#[test]
fn preserves_double_slashes_inside_strings() {
    let parsed = zen_dumps::parse_json_with_comments(
        "// leading comment\n{ \"url\": \"https://zen-browser.app//path\" // trailing\n}\n",
    )
    .unwrap();
    assert_eq!(parsed["url"], "https://zen-browser.app//path");
}
