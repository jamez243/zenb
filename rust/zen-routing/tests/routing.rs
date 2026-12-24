// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use serde::Deserialize;
use zen_routing::{
    LITTLE_WINDOW_ROUTE, MOST_RECENT_SPACE_ROUTE, Route, RoutingTable, SkipType, TabOptions,
    cached_route_uri, is_space_route, normalize_url, should_use_route_container,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    default_route_external: String,
    routes: Vec<Route>,
    uri: String,
    from_external: bool,
    expected: String,
}

#[test]
fn fixtures_match_expected_routes() {
    let cases: Vec<Fixture> = serde_json::from_str(include_str!("fixtures.json")).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let table = RoutingTable {
            default_route_external: case.default_route_external,
            routes: case.routes,
        };
        assert_eq!(
            table.route_uri(&case.uri, case.from_external),
            case.expected
        );
    }
}

#[test]
fn normalize_url_strips_scheme_www_and_single_trailing_slash() {
    assert_eq!(normalize_url(""), "");
    assert_eq!(normalize_url("  HTTPS://WWW.Example.com/  "), "Example.com");
    assert_eq!(normalize_url("http://www.a.io//"), "a.io/");
    assert_eq!(normalize_url("https://zen.app/path/"), "zen.app/path");
}

#[test]
fn skip_tab_respects_flags_and_startup_state() {
    assert_eq!(TabOptions::default().skip(true), SkipType::None);
    assert_eq!(TabOptions::default().skip(false), SkipType::RestoredTab);
    assert_eq!(
        TabOptions {
            from_external: true,
            ..Default::default()
        }
        .skip(false),
        SkipType::None
    );
    for opts in [
        TabOptions {
            skip_route: true,
            ..Default::default()
        },
        TabOptions {
            pinned: true,
            ..Default::default()
        },
        TabOptions {
            tab_group: true,
            ..Default::default()
        },
    ] {
        assert_eq!(opts.skip(true), SkipType::SkippedTab);
        assert_eq!(opts.skip(false), SkipType::SkippedTab);
    }
}

#[test]
fn route_container_override_rules() {
    assert!(should_use_route_container(None, false, Some(11)));
    assert!(should_use_route_container(None, false, None));
    assert!(should_use_route_container(Some(33), true, Some(11)));
    assert!(should_use_route_container(Some(11), false, Some(11)));
    assert!(!should_use_route_container(Some(33), false, Some(11)));
    assert!(!should_use_route_container(Some(11), false, None));
    assert!(should_use_route_container(Some(0), false, Some(0)));
}

#[test]
fn cached_route_handles_hits_misses_and_key_rotation() {
    let table1 = RoutingTable {
        default_route_external: LITTLE_WINDOW_ROUTE.into(),
        routes: vec![Route {
            id: Some("1".into()),
            reference: "github.com".into(),
            match_type: "contains".into(),
            open_in: "ws-1".into(),
        }],
    };
    let table2 = RoutingTable {
        default_route_external: MOST_RECENT_SPACE_ROUTE.into(),
        routes: vec![Route {
            id: Some("2".into()),
            reference: "github.com".into(),
            match_type: "contains".into(),
            open_in: "ws-2".into(),
        }],
    };
    let noop_regex = |_: &str, _: &str| false;

    assert!(
        cached_route_uri(
            "missing".into(),
            None,
            "https://github.com",
            false,
            noop_regex
        )
        .is_err()
    );
    assert_eq!(
        cached_route_uri(
            "rev-1".into(),
            Some(table1),
            "https://github.com",
            false,
            noop_regex
        )
        .unwrap(),
        "ws-1"
    );
    assert_eq!(
        cached_route_uri(
            "rev-1".into(),
            None,
            "https://github.com",
            false,
            noop_regex
        )
        .unwrap(),
        "ws-1"
    );
    assert!(
        cached_route_uri(
            "rev-2".into(),
            None,
            "https://github.com",
            false,
            noop_regex
        )
        .is_err()
    );
    assert_eq!(
        cached_route_uri(
            "rev-2".into(),
            Some(table2),
            "https://github.com",
            false,
            noop_regex
        )
        .unwrap(),
        "ws-2"
    );
    assert!(is_space_route("ws-2"));
    assert!(!is_space_route(MOST_RECENT_SPACE_ROUTE));
    assert!(!is_space_route(LITTLE_WINDOW_ROUTE));
}
