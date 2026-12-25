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

    let ctx = json!({
        "isDarkMode": false,
        "canBeTransparent": false,
        "allowTransparencyOnSidebar": false,
        "currentOpacity": 0.5,
        "minOpacity": 0.0,
        "maxOpacity": 1.0,
        "darkModeBias": 0.5,
        "useSystemColors": false,
        "platform": "linux"
    });
    assert_eq!(
        call(json!({ "op": "gradientBuild", "colors": [], "forToolbar": false, "ctx": ctx }))["value"],
        "#e9e9e9"
    );
    assert_eq!(
        call(json!({ "op": "gradientShouldBeDark", "accent": [10, 10, 10], "ctx": ctx }))["value"],
        false
    );
    let mut opaque_ctx = ctx.clone();
    opaque_ctx["currentOpacity"] = json!(1.0);
    assert_eq!(
        call(json!({ "op": "gradientShouldBeDark", "accent": [10, 10, 10], "ctx": opaque_ctx }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "gradientContrastRatio", "rgb1": [0, 0, 0], "rgb2": [255, 255, 255] }))
            ["value"],
        21.0
    );
    assert_eq!(
        call(
            json!({ "op": "gradientAccentColor", "accent": [100, 100, 100], "isDarkMode": false, "windowIsDark": false })
        )["value"],
        "rgb(100, 100, 100)"
    );
    assert!(
        call(json!({ "op": "gradientShadedDark", "rgb": [240, 200, 180] }))["value"].is_array()
    );
    assert!(
        call(json!({ "op": "gradientMixLinear", "rgb1": [0, 0, 0], "rgb2": [255, 255, 255], "t": 0.5 }))["value"].is_array()
    );
    assert!(
        call(json!({ "op": "gradientMixOklab", "rgb1": [0, 0, 0], "rgb2": [255, 255, 255], "t": 0.5 }))["value"].is_array()
    );
    assert!(
        call(json!({ "op": "gradientMixBase", "rgb1": [0, 0, 0], "rgb2": [255, 255, 255], "t": 0.5, "via": null }))["value"].is_array()
    );
    assert_eq!(
        call(json!({ "op": "gradientLuminance", "rgb": [0, 0, 0] }))["value"],
        0.0
    );
    assert_eq!(
        call(
            json!({ "op": "gradientBlendColors", "rgb1": [100, 100, 100], "rgb2": [0, 0, 0], "percentage": 50.0 })
        )["value"],
        json!([50, 50, 50])
    );
    assert!(
        call(json!({ "op": "gradientTitleColors", "accent": [100, 100, 100] }))["value"]["light"]
            .is_array()
    );
    assert!(
        call(json!({ "op": "gradientToolbarTextStyles", "accent": [100, 100, 100], "isDarkMode": true }))["value"]["--toolbox-textcolor"].is_string()
    );

    let recorded = call(json!({
        "op": "learnerRecord",
        "inputs": {},
        "input": "Set",
        "now": 1000.0
    }))["value"]
        .clone();
    assert_eq!(recorded["set"], json!([1.0, 1000.0]));
    assert_eq!(
        call(json!({
            "op": "learnerRank",
            "inputs": recorded,
            "query": "settings",
            "now": 1000.0
        }))["value"],
        json!({ "score": 1.0, "habitual": true })
    );

    assert_eq!(
        call(json!({ "op": "siteSearchById", "id": "youtube" }))["value"]["name"],
        "YouTube"
    );
    assert_eq!(
        call(json!({ "op": "siteSearchMatch", "typed": "yt", "value": "", "engines": [] }))["value"]
            ["id"],
        "youtube"
    );
    assert_eq!(
        call(json!({
            "op": "siteSearchUrl",
            "searchUrl": "https://www.youtube.com/results?search_query={searchTerms}",
            "query": "cute cats & dogs"
        }))["value"],
        "https://www.youtube.com/results?search_query=cute%20cats%20%26%20dogs"
    );

    assert_eq!(
        call(
            json!({ "op": "kbsNormalizeModifiers", "names": ["meta", "shift"], "platform": "macosx" })
        )["value"],
        "accel,shift"
    );
    let binding = call(json!({
        "op": "kbsBindingFrom",
        "names": ["ctrl"],
        "key": "k",
        "keycode": null,
        "platform": "linux"
    }))["value"]
        .clone();
    assert_eq!(binding, json!({ "modifiers": "accel", "key": "K" }));
    assert_eq!(
        call(json!({
            "op": "kbsSameBinding",
            "a": binding,
            "b": { "modifiers": "accel", "key": "k" },
            "platform": "linux"
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "kbsDefaultConflict", "id": "zen-copy-url" }))["value"],
        "zen"
    );
    assert_eq!(
        call(json!({ "op": "kbsDefaultConflicts" }))["value"]
            .as_array()
            .unwrap()
            .len(),
        51
    );

    assert_eq!(
        call(json!({ "op": "boostIsValidDomain", "domain": "example.com" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "boostSanitizeCss", "css": "a { background: url(https://x) }" }))["value"],
        "a { background: none }"
    );
    assert_eq!(
        call(json!({ "op": "boostIsSafeSelector", "selector": ".ad" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "boostSanitizeFilename", "name": "CON" }))["value"],
        "New Boost"
    );
    assert_eq!(
        call(json!({ "op": "boostEmptyData" }))["value"]["boostName"],
        "My Boost"
    );
    assert_eq!(
        call(json!({ "op": "boostFromShared", "data": { "customJS": "x" }, "name": "S" }))["value"]
            ["customJS"],
        ""
    );

    assert_eq!(
        call(json!({
            "op": "shareParseUrl",
            "spec": "https://example.com/split/aaaa-bbbb-cccc-dddd",
            "baseUrl": "https://example.com"
        }))["value"],
        json!({ "type": "split-view", "id": "AAAA-BBBB-CCCC-DDDD" })
    );
    assert_eq!(
        call(json!({
            "op": "shareValidateDoc",
            "doc": { "version": "1", "shared": { "type": "space", "name": "x", "items": [] } }
        }))["value"]["valid"],
        true
    );
    assert_eq!(
        call(json!({ "op": "shareHashDoc", "doc": { "b": 1, "a": 2 }, "name": "n" }))["value"],
        call(json!({ "op": "shareHashDoc", "doc": { "a": 2, "b": 1 }, "name": "n" }))["value"]
    );
    assert_eq!(
        call(json!({
            "op": "sharePruneCache",
            "entries": [{
                "hash": "k",
                "entry": { "id": "1", "link": "https://example.com/space/1", "expiresAt": null, "createdAt": 1.0 },
                "expiresAtMs": null
            }],
            "nowMs": 10.0
        }))["value"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call(json!({ "op": "shareHttpErrorCode", "status": 429 }))["value"],
        "rate-limited"
    );

    assert_eq!(
        call(json!({ "op": "syncIconUrl", "icon": "chrome://a/b.svg" }))["value"],
        "chrome://a/b.svg"
    );
    assert_eq!(
        call(json!({ "op": "syncCanonicalJson", "rawJson": "{\"b\":1,\"a\":2}" }))["value"],
        "{\"a\":2,\"b\":1}"
    );
    assert_eq!(
        call(json!({ "op": "syncRecordDigest", "kind": "tab", "rawDataJson": "{\"a\":1}" }))["value"]
            .as_str()
            .unwrap()
            .len(),
        44
    );
    assert_eq!(
        call(json!({
            "op": "syncDiff",
            "uploaded": { "a": "1" },
            "current": { "b": "2" },
            "pending": [],
            "appliedAtStamp": []
        }))["value"],
        json!(["b", "a"])
    );

    assert_eq!(
        call(json!({ "op": "actionFuzzyScore", "target": "Close Tab", "query": "close tab" }))["value"],
        1_000_000
    );
    assert_eq!(
        call(json!({ "op": "actionScore", "target": "Settings", "query": "", "isPrefixed": true }))
            ["value"],
        100
    );

    let sub_arranged = call(json!({
        "op": "arrange",
        "tree": {
            "type": "splitter",
            "direction": "column",
            "sizeInParent": 50.0,
            "children": [
                { "type": "leaf", "tabId": "x", "sizeInParent": 50.0 },
                { "type": "leaf", "tabId": "y", "sizeInParent": 50.0 }
            ]
        },
        "rootInset": { "top": 0.0, "right": 50.0, "bottom": 0.0, "left": 0.0 }
    }))["value"]
        .clone();
    assert_eq!(sub_arranged["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(sub_arranged["panes"][1]["inset"]["right"], 50.0);
    assert_eq!(
        call(json!({
            "op": "splitResize",
            "sizes": [50.0, 50.0],
            "index": 0,
            "movement": 65.0,
            "minimum": 10.0
        }))["value"],
        json!([90.0, 10.0])
    );

    assert_eq!(
        call(json!({ "op": "gradientHslToRgb", "h": 0.0, "s": 1.0, "l": 0.5 }))["value"],
        json!([255, 0, 0])
    );
    assert!(
        call(json!({ "op": "gradientRgbToHsl", "r": 255.0, "g": 0.0, "b": 0.0 }))["value"]
            .is_array()
    );
    assert_eq!(
        call(
            json!({ "op": "gradientHsbToRgb", "hue": 120.0, "saturation": 1.0, "brightness": 1.0 })
        )["value"],
        json!([0, 255, 0])
    );
    assert_eq!(
        call(json!({ "op": "gradientHexToRgb", "hex": "#abc" }))["value"],
        json!([170, 187, 204])
    );
    assert!(
        call(json!({ "op": "gradientInitialPosition", "rgb": [255.0, 0.0, 0.0] }))["value"]["x"]
            .is_number()
    );
    assert_eq!(
        call(json!({ "op": "gradientPrimaryColorIndex", "isPrimary": [false, true, false] }))["value"],
        1
    );
    assert!(
        call(json!({ "op": "gradientInterpolateWavePath", "progress": 0.5 }))["value"]
            .as_str()
            .unwrap()
            .starts_with("M 51.373 ")
    );

    assert_eq!(
        call(json!({ "op": "shareIsShareableUrl", "url": "https://example.com" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "shareIsShareableIcon", "icon": "data:image/png;base64,a" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "shareIsFolderIcon", "icon": "chrome://browser/skin/a.svg" }))["value"],
        true
    );
    assert_eq!(
        call(
            json!({ "op": "shareSerializeIcon", "icon": "moz-remote-image:1?url=chrome%3A%2F%2Fa.svg" })
        )["value"],
        "chrome://a.svg"
    );
    assert_eq!(
        call(json!({ "op": "shareParseCssColor", "value": "#102030" }))["value"],
        json!([16.0, 32.0, 48.0])
    );
    assert_eq!(
        call(
            json!({ "op": "shareSerializeTheme", "theme": { "type": "gradient", "gradientColors": [{ "c": "#102030" }] } })
        )["value"]["gradientColors"][0]["c"],
        json!([16, 32, 48])
    );
    assert_eq!(
        call(json!({ "op": "shareCreateErrorDesc", "code": "rate-limited" }))["value"],
        "zen-share-error-rate-limited-description"
    );
    assert_eq!(
        call(json!({ "op": "shareImportErrorDesc", "code": "not-found" }))["value"],
        "zen-share-import-error-dead-description"
    );

    assert_eq!(
        call(json!({ "op": "syncBuiltinId", "guid": "builtin-2" }))["value"],
        2
    );
    assert_eq!(
        call(
            json!({ "op": "syncTabMaterial", "tab": { "hasSyncId": true, "isEmpty": false, "isGlance": false, "hasLiveFolderItemId": false, "pinned": false, "essential": false } })
        )["value"],
        true
    );
    assert_eq!(
        call(
            json!({ "op": "syncTabSyncable", "tab": { "hasSyncId": true, "isEmpty": false, "isGlance": false, "hasLiveFolderItemId": false, "pinned": false, "essential": false }, "syncNormalTabs": false })
        )["value"],
        false
    );
    assert_eq!(
        call(
            json!({ "op": "syncTabIdentity", "input": { "pinned": false, "essential": false, "entries": [{ "url": "https://a.example", "title": "A" }], "index": 1, "hasStaticIcon": false, "image": "" } })
        )["value"]["url"],
        "https://a.example"
    );
    assert_eq!(
        call(
            json!({ "op": "syncChildSequence", "input": { "allTabs": [{ "zenSyncId": "t1", "zenWorkspace": "ws1" }], "syncableTabIds": ["t1"], "splitIds": [], "splitParents": {}, "splitWs": {}, "folders": [], "scope": { "space": "ws1" } } })
        )["value"],
        json!(["t1"])
    );

    assert_eq!(
        call(json!({ "op": "modSanitizeName", "name": "My Mod 2" }))["value"],
        "theme-My-Mod-"
    );
    assert_eq!(
        call(json!({ "op": "modSanitizeProp", "property": "a.b.c" }))["value"],
        "a-b-c"
    );
    assert_eq!(
        call(json!({ "op": "modCompareVersions", "v1": "1.2", "v2": "1.10" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "modApiUrl", "modId": "m1" }))["value"],
        "https://zen-browser.github.io/theme-store/themes/m1/theme.json"
    );
    assert_eq!(
        call(json!({ "op": "modValidateAssetUrl", "url": "http://example.com" }))["value"],
        "non-https"
    );
    assert_eq!(
        call(
            json!({ "op": "modFilterPreferences", "preferences": [{ "property": "a", "disabledOn": ["linux"] }, { "property": "b" }], "currentOs": "linux" })
        )["value"],
        json!([{ "property": "b" }])
    );
    assert!(
        call(json!({ "op": "modBuildStylesheet", "timestamp": "now", "mods": [] }))["value"]
            .as_str()
            .unwrap()
            .contains("/* End of Zen Mods */")
    );

    assert_eq!(
        call(json!({ "op": "rssValidRoot", "localName": "rss" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "rssIsHttpUrl", "url": "https://example.com/feed" }))["value"],
        true
    );
    assert_eq!(
        call(
            json!({ "op": "rssFilterItems", "items": [{ "url": "https://a.com", "hasDate": true, "dateMs": 100.0 }], "timeRange": 50.0, "cutoffTime": 50.0, "maxItems": 5 })
        )["value"],
        json!([0])
    );
    assert_eq!(
        call(json!({ "op": "rssOptions", "maxItems": 10, "timeRange": 0 }))["value"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        call(
            json!({ "op": "githubBuildQueries", "input": { "folderType": "issues", "isJsonApi": false, "authorMe": true, "assignedMe": false, "reviewRequested": false, "includeDrafts": true, "repoExcludes": [] } })
        )["value"]["hasAnyFilter"],
        true
    );
    assert_eq!(call(json!({ "op": "githubOptions", "input": { "folderType": "issues", "authorMe": false, "assignedMe": true, "reviewRequested": false, "includeDrafts": true, "repos": [], "repoExcludes": [] } }))["value"].as_array().unwrap().len(), 6);
    assert_eq!(
        call(json!({ "op": "githubParseIssuePath", "pathname": "/o/r/issues/7" }))["value"],
        json!({ "repo": "o/r", "number": "7" })
    );

    // Wave 5: migration
    assert_eq!(
        call(json!({
            "op": "migrationParseArcSidebar",
            "sidebar": { "sidebar": { "containers": [] } }
        }))["value"],
        json!({ "favorites": [], "spaces": [] })
    );
    assert_eq!(
        call(json!({
            "op": "migrationFilterArcPlan",
            "plan": { "favorites": [], "spaces": [{ "id": "s1", "profile": "Work" }, { "id": "s2", "profile": "Default" }] },
            "profileId": "Work"
        }))["value"]["spaces"],
        json!([{ "id": "s1", "profile": "Work" }])
    );
    assert_eq!(
        call(json!({
            "op": "migrationSpaceThemeFromArc",
            "theme": { "colors": [[51, 102, 153]], "intensity": 0.5, "noise": 0.5, "overlay": "grain" },
            "isMacos": true
        }))["value"]["opacity"],
        0.55
    );
    assert_eq!(
        call(json!({
            "op": "migrationBookmarkTreeToItems",
            "children": [{ "type": 2, "title": "F", "children": [{ "url": "https://example.com", "title": "Ex" }] }],
            "typeFolder": 2,
            "typeBookmark": 1
        }))["value"],
        json!([{ "type": "folder", "title": "F", "items": [{ "type": "tab", "url": "https://example.com/", "title": "Ex" }] }])
    );

    // Wave 5: integrations
    assert!(
        call(json!({
            "op": "googleSapisidAuth",
            "tsMs": 1000,
            "origin": "https://calendar.google.com",
            "sapisid": "abc"
        }))["value"]
            .as_str()
            .unwrap()
            .starts_with("SAPISIDHASH 1000_")
    );
    assert_eq!(
        call(json!({ "op": "googleCalendarUsableKey", "key": "no-cal-key" }))["value"],
        ""
    );
    assert_eq!(
        call(json!({
            "op": "googleCalendarSelectCalendars",
            "items": [{ "id": "a", "selected": true, "primary": false }, { "id": "b", "selected": true, "primary": true }],
            "fallbackEmail": "fb@example.com"
        }))["value"][0]["id"],
        "b"
    );
    assert_eq!(
        call(json!({
            "op": "googleCalendarMergeEvents",
            "lists": [[{ "id": "e1", "allDay": false, "start": 10.0, "end": 20.0 }]],
            "nowMs": 0.0,
            "endMs": 100.0
        }))["value"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call(json!({ "op": "calendarIsWebUrl", "url": "https://meet.google.com/x" }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "calendarFindAccountEmail", "html": "<span>hi@example.org</span>" }))["value"],
        "hi@example.org"
    );
    assert_eq!(
        call(json!({
            "op": "calendarParseEvents",
            "payload": { "items": [{ "id": "x", "summary": "Standup", "start": { "date": "2026-12-10" }, "end": { "date": "2026-12-11" } }] },
            "localTimes": { "2026-12-10T00:00:00": 100.0, "2026-12-11T00:00:00": 200.0 }
        }))["value"][0]["start"],
        100
    );
    assert_eq!(
        call(
            json!({ "op": "googleIntegrationScope", "app": "mail", "filePath": "/mail/u/1/", "query": "" })
        )["value"],
        "1"
    );
    assert_eq!(
        call(
            json!({ "op": "gmailMessageId", "href": "https://mail.google.com/?message_id=abc&x=1" })
        )["value"],
        "abc"
    );
    assert_eq!(
        call(json!({
            "op": "gmailParseInboxFeed",
            "xml": "<feed><title>Gmail - Inbox for a@b.com</title></feed>"
        }))["value"]["email"],
        "a@b.com"
    );
    assert_eq!(
        call(json!({ "op": "githubParsePullUrl", "filePath": "/a/b/pull/9" }))["value"],
        json!({ "repo": "a/b", "number": 9 })
    );
    assert_eq!(
        call(json!({ "op": "githubAuthorName", "login": "renovate[bot]" }))["value"],
        "renovate"
    );
    assert_eq!(
        call(json!({
            "op": "githubPullItem",
            "pr": { "repoNameWithOwner": "a/b", "number": 3, "author": { "displayLogin": "bot[bot]" }, "permalink": "https://github.com/a/b/pull/3" }
        }))["value"]["id"],
        "a/b#3"
    );
    assert_eq!(
        call(json!({
            "op": "figmaParseRecentFiles",
            "json": { "meta": { "recent_files": [{ "key": "k1", "name": "UI" }] } }
        }))["value"][0]["id"],
        "k1"
    );
    assert_eq!(
        call(json!({
            "op": "notionWorkspacesOf",
            "json": { "recordMap": { "space": { "s1": { "value": { "name": "Zen" } } } } }
        }))["value"],
        json!([{ "id": "s1", "name": "Zen" }])
    );
    assert_eq!(
        call(json!({
            "op": "notionParseRecentPages",
            "json": { "pages": [{ "id": "p1", "name": "Home", "visitedAt": 5 }] }
        }))["value"][0]["id"],
        "p1"
    );
    assert_eq!(
        call(json!({
            "op": "notionItemUrl",
            "origin": "https://app.notion.com",
            "id": "ab-cd",
            "title": "My Page"
        }))["value"],
        "https://app.notion.com/p/My-Page-abcd"
    );

    // Wave 5: library
    assert_eq!(
        call(json!({ "op": "libraryExtensionOf", "fileName": "a/b/File.PDF" }))["value"],
        "pdf"
    );
    assert_eq!(
        call(json!({ "op": "libraryMediaKindOf", "contentType": "", "extension": "mkv" }))["value"],
        "video"
    );
    assert_eq!(
        call(json!({ "op": "libraryFileGroupOf", "contentType": "image/png", "extension": "png" }))
            ["value"],
        "images"
    );
    assert_eq!(
        call(json!({ "op": "libraryCanDrawThumbnail", "contentType": "image/svg+xml" }))["value"],
        false
    );
    assert_eq!(
        call(json!({
            "op": "libraryBlockedL10nId",
            "verdict": "u",
            "uncommon": "u",
            "insecure": "i",
            "unwanted": "w"
        }))["value"],
        "downloads-blocked-uncommon"
    );
    assert_eq!(
        call(json!({
            "op": "libraryCanRetryDownload",
            "stopped": true,
            "succeeded": false,
            "blocked": false,
            "canceled": true,
            "hasError": false
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({
            "op": "libraryFormatTransferText",
            "current": "10",
            "currentUnit": "MB",
            "totalValue": "20",
            "totalUnit": "MB",
            "hasProgress": true,
            "rate": "2 MB/s",
            "timeLeft": "5s"
        }))["value"],
        "10/20 MB · 2 MB/s · 5s"
    );

    // Wave 5: little window
    assert_eq!(
        call(json!({
            "op": "littleWindowSize",
            "storedWidth": "900px",
            "storedHeight": "500",
            "availWidth": 800.0,
            "availHeight": 600.0
        }))["value"],
        json!({ "width": 800.0, "height": 500.0 })
    );
    assert_eq!(
        call(json!({
            "op": "littleWindowPosition",
            "input": {
                "width": 600.0,
                "height": 400.0,
                "pointerX": 100.0,
                "pointerY": 100.0,
                "availLeft": 0.0,
                "availTop": 0.0,
                "availWidth": 2000.0,
                "availHeight": 1200.0,
                "screenScale": 1.0,
                "featuresScale": 1.0,
                "atPointer": false
            }
        }))["value"],
        json!({ "left": 700, "top": 400 })
    );
    assert_eq!(
        call(json!({
            "op": "littleWindowFeatures",
            "width": 680.0,
            "height": 66.0,
            "position": null
        }))["value"],
        "width=680,height=66,centerscreen"
    );

    // Wave 6: session
    assert_eq!(
        call(json!({
            "op": "sessionBackupRecoveryOrder",
            "cleanPath": "b/clean.jsonlz4",
            "recoveryPath": "b/recovery.baklz4",
            "prefix": "b/zen-sessions-",
            "children": ["b/zen-sessions-1", "b/zen-sessions-2", "b/other"]
        }))["value"],
        json!([
            "b/clean.jsonlz4",
            "b/recovery.baklz4",
            "b/zen-sessions-2",
            "b/zen-sessions-1"
        ])
    );
    assert_eq!(
        call(json!({
            "op": "sessionBackupFilename",
            "year": 2026,
            "month": 12,
            "day": 5,
            "hour": 14,
            "hourSpan": 3
        }))["value"],
        "zen-sessions-2026-12-05-12.jsonlz4"
    );
    assert_eq!(
        call(json!({
            "op": "sessionBackupsToDelete",
            "prefix": "b/zen-sessions-",
            "children": ["b/zen-sessions-1", "b/zen-sessions-2", "b/zen-sessions-3"],
            "maxBackups": 1
        }))["value"],
        json!(["b/zen-sessions-1", "b/zen-sessions-2"])
    );
    assert_eq!(
        call(json!({
            "op": "sessionIsWindowSaveable",
            "flags": { "isPopup": false, "isTaskbarTab": false, "isZenUnsynced": false, "spacesLen": 1 }
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({
            "op": "sessionIsNormalWindow",
            "flags": { "isPrivate": true, "spacesLen": 1 }
        }))["value"],
        false
    );
    assert_eq!(
        call(json!({
            "op": "sessionShouldRestoreOnlyPinned",
            "buildId": "2",
            "lastBuildId": "2",
            "startupPage": 1,
            "permanentPrivateBrowsing": false
        }))["value"],
        json!({ "buildIdChanged": false, "restoreOnlyPinned": true })
    );
    assert_eq!(
        call(json!({
            "op": "sessionCollectUsedTabs",
            "tabs": [
                { "winIdx": 0, "tabIdx": 0, "syncIdKind": "string", "syncId": "a", "entriesLen": 1, "firstEntryUrl": "about:blank", "isActiveTab": true },
                { "winIdx": 1, "tabIdx": 0, "syncIdKind": "string", "syncId": "a", "entriesLen": 1, "firstEntryUrl": "https://ok.test" }
            ]
        }))["value"],
        json!([[1, 0]])
    );
    assert_eq!(
        call(json!({
            "op": "sessionSelectMigrationWindowFallback",
            "hasWindows": false,
            "closedWindows": [{ "isPrivate": true }, { "isPopup": false }]
        }))["value"],
        json!({ "action": "useClosedWindow", "index": 1 })
    );
    assert_eq!(
        call(json!({
            "op": "sessionMigratePinLabels",
            "pins": [{ "uuid": "p1", "title": "Renamed", "editedTitle": true }],
            "storeIds": ["p1", "p2"]
        }))["value"],
        json!([{ "action": "set", "title": "Renamed" }, { "action": "leave" }])
    );

    // Wave 6: media
    assert_eq!(
        call(json!({ "op": "mediaFormatTime", "seconds": 65.2 }))["value"],
        "1:06"
    );
    assert_eq!(
        call(json!({
            "op": "mediaPositionSnapshot",
            "position": 30.0,
            "duration": 120.0,
            "durationInfinite": false
        }))["value"]["progress"],
        25.0
    );
    assert_eq!(
        call(json!({
            "op": "mediaAdvancePosition",
            "position": 119.0,
            "duration": 120.0,
            "playbackRate": 2.0
        }))["value"]["position"],
        120.0
    );
    assert_eq!(
        call(json!({ "op": "mediaSeekPosition", "percent": 50.0, "duration": 180.0 }))["value"]["formatted"],
        "1:30"
    );
    assert_eq!(
        call(json!({
            "op": "mediaCanPip",
            "isSharing": false,
            "totalPipCount": 1,
            "totalPipDisabled": 0,
            "respectPipDisabled": true
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({
            "op": "mediaCardVisible",
            "isSharing": false,
            "isPipOrFullscreen": false,
            "selectedBrowserId": 1,
            "cardBrowserId": 2
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "mediaStackLayout", "visibleCount": 4 }))["value"]["stackBehind"],
        2
    );

    // Wave 6: toolbar & portrait
    assert_eq!(
        call(json!({
            "op": "toolbarIsLocalDevUri",
            "scheme": "http",
            "asciiHost": "::1"
        }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "toolbarRelativeLuminance", "rgb": [0.0, 0.0, 0.0] }))["value"],
        0.0
    );
    let packed = call(json!({ "op": "toolbarPackColor", "rgb": [20.0, 40.0, 160.0] }))["value"]
        .as_u64()
        .unwrap();
    assert_eq!(
        call(json!({ "op": "toolbarFormatBoostedColor", "boosted": packed }))["value"],
        json!({ "css": "rgb(20,40,160)", "colorScheme": "dark" })
    );
    assert_eq!(
        call(json!({
            "op": "toolbarAddressParts",
            "scheme": "https",
            "displayHost": "www.example.com",
            "baseDomain": "example.com",
            "spec": "www.example.com/",
            "fullUrl": false
        }))["value"],
        json!(["", "example.com", ""])
    );
    assert_eq!(
        call(json!({
            "op": "toolbarDeveloperHostSublabel",
            "hostPort": "www.localhost:3000",
            "host": "localhost"
        }))["value"],
        "localhost:3000"
    );
    assert_eq!(
        call(json!({ "op": "portraitDetectMime", "header": [0x89, 0x50, 0x4e, 0x47] }))["value"],
        "image/png"
    );
    assert_eq!(
        call(json!({ "op": "portraitEase", "progress": 0.5, "easeOut": true }))["value"],
        0.75
    );
    assert_eq!(
        call(json!({ "op": "portraitLerpHue", "from": 350.0, "to": 10.0, "progress": 0.5 }))["value"],
        360.0
    );
    assert_eq!(
        call(json!({ "op": "portraitGradientColors", "hue": 48.0 }))["value"]["topLeft"],
        "oklch(80% 0.14 18 / 1)"
    );
    assert_eq!(
        call(json!({
            "op": "portraitLayout",
            "screenWidth": 1000.0,
            "screenHeight": 500.0,
            "dpr": 2.0,
            "snapshotWidth": 1600.0,
            "snapshotHeight": 1000.0
        }))["value"]["cardWidth"],
        1216.0
    );
    assert_eq!(
        call(json!({
            "op": "portraitCoverRect",
            "targetWidth": 64.0,
            "targetHeight": 64.0,
            "imageWidth": 200.0,
            "imageHeight": 100.0
        }))["value"]["x"],
        -32.0
    );

    // Wave 6: sync applier
    assert_eq!(
        call(json!({
            "op": "syncClassifyBatch",
            "records": [
                { "id": "layout", "deleted": true },
                { "id": "s1", "hasData": true, "kind": "space" }
            ],
            "syncNormalTabs": false
        }))["value"],
        json!({
            "containers": [],
            "spaces": [1],
            "tabs": [],
            "folders": [],
            "splits": [],
            "layout": null,
            "deleted": [],
            "handled": [0, 1]
        })
    );
    assert_eq!(
        call(json!({
            "op": "syncOrderFolders",
            "folders": [
                { "key": "child", "parentFolderId": "root" },
                { "key": "root", "parentFolderId": null }
            ]
        }))["value"],
        json!([1, 0])
    );
    assert_eq!(
        call(json!({
            "op": "syncShouldRetargetTab",
            "entries": [{ "url": "https://a.test", "title": "A" }],
            "index": 1,
            "targetUrl": "https://a.test",
            "targetTitle": "A"
        }))["value"],
        false
    );
    assert_eq!(
        call(json!({
            "op": "syncMergeSpaceOrder",
            "currentUuids": ["a", "b", "c"],
            "layoutUuids": ["c", "a"]
        }))["value"],
        json!([2, 0, 1])
    );

    // Wave 6: sidebar urlbar
    assert_eq!(
        call(json!({
            "op": "sidebarScore",
            "tokens": ["zen"],
            "text": "zen docs"
        }))["value"],
        0.375
    );
    assert_eq!(
        call(json!({
            "op": "sidebarMatchFolders",
            "folders": [{ "id": "f1", "name": "Zen", "workspaceId": "ws1" }],
            "spaces": [{ "uuid": "ws1", "name": "Work" }],
            "tokens": ["zen"],
            "maxResults": 10
        }))["value"][0]["path"],
        "Work / Zen"
    );
    assert_eq!(
        call(json!({
            "op": "sidebarMatchTabs",
            "tabs": [{
                "zenEssential": false,
                "zenWorkspace": "ws1",
                "zenStaticLabel": "Invoice",
                "index": 1,
                "userContextId": 0,
                "entries": [{ "url": "https://example.com/", "title": "Home" }]
            }],
            "openTabsByUrl": { "https://example.com/": [{ "userContextId": 0, "tabGroup": null }] },
            "activeSpace": "ws1",
            "currentPage": "about:newtab",
            "tokens": ["inv"],
            "maxResults": 10
        }))["value"][0]["title"],
        "Invoice"
    );

    // Wave 7: motion
    assert_eq!(
        call(json!({ "op": "motionSpringProgress", "durationMs": 0.0, "bounce": 0.2 }))["value"]["progress"],
        json!([0.0, 1.0])
    );
    assert!(
        call(json!({ "op": "motionSpringVisualDuration", "durationMs": 350.0, "bounce": 0.2 }))["value"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert_eq!(
        call(json!({ "op": "motionSoftenSettle", "progress": [0.0, 0.5] }))["value"],
        json!([0.0, 0.5])
    );
    assert!(
        call(json!({ "op": "motionOpeningSpring", "durationMs": 350.0, "bounce": 0.2 }))["value"]["progress"]
            .as_array()
            .unwrap()
            .len()
            >= 13
    );
    assert_eq!(
        call(json!({
            "op": "motionGlanceArcSequence",
            "clientX": 100.0,
            "clientY": 80.0,
            "width": 200.0,
            "height": 40.0,
            "refWidth": 1200.0,
            "refHeight": 800.0,
            "viewportHeight": 900.0,
            "direction": "opening",
            "openingDurationMs": 350.0,
            "bounce": 0.2
        }))["value"]["x"]
            .as_array()
            .unwrap()
            .len(),
        91
    );
    assert_eq!(
        call(json!({
            "op": "motionDownloadArcSequence",
            "startX": 200.0,
            "startY": 100.0,
            "endX": 50.0,
            "endY": 700.0,
            "viewportHeight": 1000.0
        }))["value"]["offset"]
            .as_array()
            .unwrap()
            .len(),
        61
    );
    assert_eq!(
        call(json!({
            "op": "motionIsRectVisible",
            "top": 0.0,
            "left": 0.0,
            "bottom": 0.0,
            "right": 0.0,
            "viewportWidth": 1280.0,
            "viewportHeight": 720.0
        }))["value"],
        false
    );
    assert_eq!(
        call(
            json!({ "op": "motionDownloadTabsOnRight", "popupPosition": 1, "verticalRightSide": true })
        )["value"],
        false
    );
    assert_eq!(
        call(json!({
            "op": "motionPanelUiPosition",
            "inSidebarTopButtons": true,
            "singleToolbar": false,
            "tabsOnRight": false,
            "panelId": null
        }))["value"],
        "topleft topleft"
    );
    assert_eq!(
        call(json!({ "op": "motionEscapeXulText", "text": "<a>&b>" }))["value"],
        "&lt;a&gt;&amp;b&gt;"
    );
    assert_eq!(
        call(json!({
            "op": "motionSwipeUpdate",
            "deltaRaw": 10.0,
            "deltaMultiplier": 1.0,
            "lastDelta": 4.0,
            "stripWidth": 0.0
        }))["value"]["translateX"],
        4.0
    );
    assert_eq!(
        call(json!({
            "op": "motionSwipeDecideAction",
            "translateX": -5.0,
            "allowedLibrary": true,
            "allowedAddSpace": true,
            "libraryOnRight": true
        }))["value"],
        "library"
    );
    assert_eq!(
        call(json!({
            "op": "motionSwipeDirection",
            "isDirectionRight": true,
            "isRtl": false,
            "naturalScroll": true
        }))["value"],
        -1
    );
    assert_eq!(
        call(json!({
            "op": "motionAddSwipeProgress",
            "gestureAmount": 0.85,
            "libraryOnRight": true,
            "tabsOnRight": false,
            "prevProgress": 0.9
        }))["value"]["toggledReady"],
        true
    );
    assert_eq!(
        call(json!({
            "op": "motionAddSwipeVisuals",
            "value": 0.0,
            "tabsOnRight": false,
            "prevProgress": 1.1
        }))["value"]["toggledReady"],
        true
    );

    // Wave 7: fetch
    assert_eq!(
        call(json!({ "op": "fetchNormalizeEncodingLabel", "label": "latin1" }))["value"],
        "windows-1252"
    );
    assert_eq!(
        call(
            json!({ "op": "fetchParseContentType", "contentType": "Text/HTML; charset=\"utf-8\"" })
        )["value"],
        json!({ "mimeType": "text/html", "charset": "utf-8" })
    );
    assert_eq!(
        call(json!({
            "op": "fetchSniffCharset",
            "bom": [0xfe, 0xff],
            "head": "<meta charset=\"latin1\">",
            "headerCharset": "shift_jis"
        }))["value"],
        "utf-16be"
    );

    // Wave 7: settings
    assert_eq!(
        call(json!({ "op": "settingsShortcutKeys", "shortcut": "⇧⌘N" }))["value"],
        json!(["⇧", "⌘", "N"])
    );
    assert!(
        call(json!({ "op": "settingsPointerLean", "dx": 100.0, "dy": -50.0, "dpr": 2.0 }))["value"]
            ["x"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert_eq!(
        call(json!({
            "op": "settingsConflictState",
            "hasRow": true,
            "hasWindow": true,
            "hasShortcut": true,
            "isInternal": false,
            "conflictsEnabled": true,
            "sitePermissionDenied": false,
            "conflictLocked": false,
            "currentConflict": "ask"
        }))["value"]["descriptionL10nId"],
        "zen-settings-window-shortcuts-conflict-both-description"
    );
    assert_eq!(
        call(json!({
            "op": "settingsFilterShortcuts",
            "query": "compact",
            "sections": [{ "rows": [{ "label": "Compact Mode", "shortcut": "Ctrl+C" }] }]
        }))["value"]["anyMatch"],
        true
    );
    assert_eq!(
        call(json!({ "op": "settingsTriggerDisplay", "value": "accel+shift", "isMac": true }))["value"],
        "⇧⌘"
    );
    assert_eq!(
        call(json!({
            "op": "settingsFilterPanes",
            "rawQuery": "dark",
            "categories": [{
                "name": "appearance",
                "label": "Appearance",
                "hidden": false,
                "nonGroupChildCount": 0,
                "groups": [{
                    "hiddenWithinPane": false,
                    "headingText": "Theme",
                    "fullText": "Theme Dark",
                    "rows": [{ "hiddenWithinGroup": false, "text": "Dark mode" }]
                }]
            }]
        }))["value"]["anyMatch"],
        true
    );

    // Wave 7: urlbar & site-data
    assert_eq!(
        call(json!({ "op": "urlbarTrimDomain", "url": "https://www.zen-browser.app/a" }))["value"],
        "zen-browser.app"
    );
    assert_eq!(
        call(json!({
            "op": "urlbarOpenLinkWhere",
            "url": "https://b.test/",
            "currentUrl": "https://a.test/",
            "urlHost": "b.test",
            "currentHost": "a.test",
            "openWhere": "current",
            "isPinned": true,
            "openPinnedInNewTab": true
        }))["value"],
        "tab"
    );
    assert_eq!(
        call(json!({ "op": "urlbarMatchesCloseToken", "tokenId": 7, "eventCloseSeq": 7 }))["value"],
        true
    );
    assert_eq!(
        call(json!({ "op": "siteDataCanCopyUrl", "scheme": "https" }))["value"],
        true
    );
    assert_eq!(
        call(json!({
            "op": "siteDataSecurityIdentity",
            "isSecureInternalUi": false,
            "hasExtensionPolicy": false,
            "uriHasHost": true,
            "isSecureConnection": true,
            "isCertUserOverridden": false,
            "isCertErrorPage": false,
            "isAboutHttpsOnlyErrorPage": false
        }))["value"]["identity"],
        "secure"
    );
    assert_eq!(
        call(json!({
            "op": "siteDataPermissionStateL10n",
            "id": "site-protection",
            "state": 1,
            "allow": 1,
            "block": 2,
            "autoplayBlockedAll": 5
        }))["value"],
        "zen-site-data-protections-enabled"
    );
    assert_eq!(
        call(json!({
            "op": "siteDataBuildPermissions",
            "permissions": [],
            "permKeyDelimiter": "^",
            "allow": 1,
            "block": 2,
            "prompt": 3,
            "autoplayBlockedAll": 5,
            "scopeRequest": 1,
            "scopePersistent": 2,
            "sharing": { "geo": true },
            "scheme": "https",
            "hasProtectionException": false,
            "developerModeVisible": false,
            "developerModeAllowed": false
        }))["value"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        call(json!({
            "op": "urlbarMatchSpacesAndFolders",
            "query": "",
            "rawSearchString": "",
            "isSpaceSearch": true,
            "isPrefixed": true,
            "entries": [{ "index": 0, "label": "Switch", "prettyName": "Work" }]
        }))["value"][0]["sourceKind"],
        "workspaces"
    );

    // Wave 7: live folders
    assert_eq!(
        call(json!({
            "op": "liveFolderReconcileFetch",
            "folderId": "f1",
            "fetchedItemIds": ["a"],
            "existingTabItemIds": ["f1:old"],
            "dismissedItems": ["f1:stale"]
        }))["value"],
        json!({
            "outdatedTabIndices": [0],
            "prunedDismissedIds": ["f1:stale"],
            "newItemIndices": [0]
        })
    );
    assert_eq!(
        call(json!({
            "op": "liveFolderSyncableState",
            "state": { "url": "https://feed.test", "lastFetched": 10, "lastErrorId": "e" }
        }))["value"],
        json!({ "url": "https://feed.test" })
    );
    assert_eq!(
        call(json!({ "op": "liveFolderDefaultState", "state": {} }))["value"]["interval"],
        1800000
    );
    assert_eq!(
        call(json!({
            "op": "liveFolderFilterDismissed",
            "folderId": "f1",
            "dismissedItems": ["f1:a", "f2:b"],
            "keepMatching": false
        }))["value"],
        json!(["f2:b"])
    );
}
