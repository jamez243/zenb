// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::collections::BTreeMap;

use zen_core::urlbar::{
    EngineInput, MAX_INPUTS_PER_COMMAND, SiteSearchMatch, SiteSearchSite, encode_uri_component,
    learner_rank, learner_record, match_site_search, normalize_domain, site_search_url,
};

const DAY: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

#[test]
fn learner_records_decays_forgets_and_caps_at_16() {
    let now = 1_000_000.0 * DAY;
    let empty = BTreeMap::new();
    let picks = learner_record(&empty, "  Set ", now);
    assert!(picks.contains_key("set"));
    assert_eq!(learner_rank(&picks, "set", now).score, 1.0);
    assert!(learner_rank(&picks, "settings", now).habitual);
    assert!(!learner_rank(&picks, "s", now).habitual);
    assert_eq!(learner_rank(&picks, "set", now + 30.0 * DAY).score, 0.5);
    assert!(learner_rank(&picks, "set", now + 30.0 * DAY).habitual);
    assert!(!learner_rank(&picks, "set", now + 90.0 * DAY).habitual);

    let renewed = learner_record(&picks, "set", now + 30.0 * DAY);
    assert_eq!(learner_rank(&renewed, "set", now + 30.0 * DAY).score, 1.5);

    let after_forget = learner_record(&picks, "other", now + 400.0 * DAY);
    assert!(!after_forget.contains_key("set"));
    assert!(after_forget.contains_key("other"));

    let mut many = BTreeMap::new();
    for i in 0..25 {
        many = learner_record(&many, &format!("cmd-{i}"), now + i as f64 * 1000.0);
    }
    assert_eq!(many.len(), MAX_INPUTS_PER_COMMAND);
}

#[test]
fn site_search_normalizes_encodes_and_prioritizes_matches() {
    assert_eq!(normalize_domain("HTTPS://www.YouTube.com/"), "youtube.com");
    assert_eq!(
        encode_uri_component("cute cats & dogs!"),
        "cute%20cats%20%26%20dogs!"
    );
    let url = "https://www.youtube.com/results?search_query={searchTerms}";
    assert_eq!(
        site_search_url(url, "").unwrap(),
        "https://www.youtube.com/"
    );
    assert_eq!(
        site_search_url(url, "cute cats & dogs").unwrap(),
        "https://www.youtube.com/results?search_query=cute%20cats%20%26%20dogs"
    );

    let sites = vec![SiteSearchSite {
        id: "youtube".into(),
        name: "YouTube".into(),
        domains: vec!["youtube.com".into()],
        keywords: vec!["yt".into()],
        search_url: url.into(),
        color: "#ff0033".into(),
    }];
    let engines = vec![
        EngineInput {
            name: "Zen Engine".into(),
            aliases: vec!["ze".into()],
            search_url_domain: "zen-engine.example.com".into(),
        },
        EngineInput {
            name: "Empty Domain Engine".into(),
            aliases: vec!["".into()],
            search_url_domain: "".into(),
        },
    ];

    assert!(matches!(
        match_site_search("YT", "other", &sites, &engines),
        Some(SiteSearchMatch::Site(s)) if s.id == "youtube"
    ));
    assert!(matches!(
        match_site_search("other", "https://www.youtube.com/", &sites, &engines),
        Some(SiteSearchMatch::Site(s)) if s.id == "youtube"
    ));
    assert!(matches!(
        match_site_search("ze", "other", &sites, &engines),
        Some(SiteSearchMatch::Engine(e)) if e.engine_name == "Zen Engine"
    ));
    assert!(matches!(
        match_site_search("other", "zen-engine.example.com", &sites, &engines),
        Some(SiteSearchMatch::Engine(e)) if e.engine_name == "Zen Engine"
    ));
    assert!(match_site_search("hello", "youtube.com/watch", &sites, &engines).is_none());
    assert!(match_site_search("", "", &sites, &engines).is_none());
    assert!(match_site_search("   ", "   ", &sites, &engines).is_none());
}

#[test]
fn action_fuzzy_scoring_prioritizes_exact_and_prefix() {
    use zen_core::urlbar::{
        EXACT_MATCH_SCORE, PREFIX_MATCH_SCORE, calculate_fuzzy_score, score_action_match,
    };

    assert_eq!(calculate_fuzzy_score("", "abc"), 0);
    assert_eq!(calculate_fuzzy_score("abc", ""), 0);
    assert_eq!(
        calculate_fuzzy_score("Close Tab", "close tab"),
        EXACT_MATCH_SCORE
    );
    assert_eq!(
        calculate_fuzzy_score("Close Tab Now", "close tab"),
        PREFIX_MATCH_SCORE + 9
    );
    assert!(
        calculate_fuzzy_score("Close Tab", "close tab")
            > calculate_fuzzy_score("Reopen Closed Tab", "close tab")
    );
    assert_eq!(score_action_match("Settings", "", true), 100);
    assert_eq!(score_action_match("Settings", "", false), 0);
    // Short fuzzy match passes prefixed threshold (>30) but not unprefixed (>92).
    let short_fuzzy = calculate_fuzzy_score("Open Settings", "st");
    assert!(short_fuzzy > 0 && short_fuzzy <= 92);
    assert_eq!(score_action_match("Open Settings", "st", false), 0);
    // A word-start two-char match ("o"+"s") scores 25+25-pen; verify threshold cutoff directly.
    assert!(score_action_match("a b", "ab", true) > 30);
    assert_eq!(score_action_match("a b", "ab", false), 0);
}
