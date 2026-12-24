// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use serde_json::{Value, json};
use zen_browser::dispatch;

fn call(req: Value) -> Value {
    let bytes = dispatch(&serde_json::to_vec(&req).unwrap(), |pat, uri| {
        uri.to_ascii_lowercase().contains(&pat.to_ascii_lowercase())
    });
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn dispatches_every_request_variant_and_reports_invalid_json() {
    assert!(dispatch(b"{bad", |_, _| false).starts_with(br#"{"error":"#));

    let routed = call(json!({
        "op": "route",
        "uri": "https://github.com/zen",
        "fromExternal": false,
        "table": {
            "defaultRouteExternal": "little-window",
            "routes": [{ "reference": "github", "matchType": "contains", "openIn": "ws-1" }]
        }
    }));
    assert_eq!(routed["value"], "ws-1");

    let miss = call(json!({
        "op": "cachedRoute",
        "key": "never-loaded",
        "uri": "https://github.com",
        "fromExternal": false,
        "table": null
    }));
    assert_eq!(miss["error"], "routing table cache miss");

    let cached = call(json!({
        "op": "cachedRoute",
        "key": "rev-a",
        "uri": "https://github.com",
        "fromExternal": false,
        "table": {
            "defaultRouteExternal": "little-window",
            "routes": [{ "reference": "github", "matchType": "contains", "openIn": "ws-a" }]
        }
    }));
    assert_eq!(cached["value"], "ws-a");

    let hit = call(json!({
        "op": "cachedRoute",
        "key": "rev-a",
        "uri": "https://github.com/foo",
        "fromExternal": false,
        "table": null
    }));
    assert_eq!(hit["value"], "ws-a");

    assert_eq!(
        call(json!({
            "op": "useContainer",
            "userContextId": 3,
            "fromExternal": false,
            "activeContainer": 3
        }))["value"],
        true
    );

    assert_eq!(
        call(json!({
            "op": "skipTab",
            "options": { "pinned": true },
            "startupReady": true
        }))["value"],
        "skipped_tab"
    );

    assert_eq!(
        call(json!({
            "op": "matches",
            "uri": "https://zen.app",
            "route": { "reference": "ZEN", "matchType": "regex" }
        }))["value"],
        true
    );

    let tree = call(json!({
        "op": "split",
        "tabs": ["a", "b", "c"],
        "gridType": "grid"
    }))["value"]
        .clone();
    assert_eq!(tree["direction"], "row");

    let arranged = call(json!({ "op": "arrange", "tree": tree }))["value"].clone();
    assert_eq!(arranged["panes"][1]["inset"]["top"], 50.0);

    let resized = call(json!({
        "op": "resize",
        "tree": tree,
        "path": [],
        "index": 0,
        "movement": 20.0,
        "minimum": 10.0
    }))["value"]
        .clone();
    assert_eq!(resized["children"][1]["sizeInParent"], 30.0);

    let moved = call(json!({
        "op": "move",
        "tree": tree,
        "tab": "b",
        "target": "c",
        "side": "center"
    }))["value"]
        .clone();
    assert_eq!(moved["children"][1]["tabId"], "b");

    assert_eq!(
        call(json!({
            "op": "boost",
            "original": 0x0012_3456u32,
            "accent": 0xff00_00ffu32,
            "rotation": 30.0,
            "invert": true,
            "floor": 15
        }))["value"],
        0x0012_3456u32
    );

    let settings = call(json!({ "op": "updateSettings" }))["value"].clone();
    assert_eq!(settings["timeout"], 15000);
    assert_eq!(
        call(json!({
            "op": "showUpdate",
            "version": "2",
            "lastVersion": "1",
            "testing": false,
            "enabled": true
        }))["value"],
        true
    );
}
