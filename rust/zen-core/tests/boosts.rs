// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use zen_core::boosts::{
    filter_color_channel, invert_color_channel, ns_get_a, ns_get_b, ns_get_g, ns_get_r, ns_rgba,
    precompute_accent, resolve_color, rotate_accent,
};

const COLORS: [u32; 8] = [
    ns_rgba(255, 0, 0, 255),
    ns_rgba(0, 255, 0, 255),
    ns_rgba(0, 0, 255, 255),
    ns_rgba(0, 0, 0, 255),
    ns_rgba(255, 255, 255, 255),
    ns_rgba(128, 128, 128, 255),
    ns_rgba(18, 52, 86, 200),
    ns_rgba(240, 17, 99, 1),
];

#[test]
fn preserves_alpha() {
    let accent = precompute_accent(ns_rgba(80, 120, 200, 180));
    let complementary = rotate_accent(&accent, 180.0);
    for c in COLORS {
        let out = filter_color_channel(c, &accent, &complementary);
        assert_eq!(ns_get_a(out), ns_get_a(c));
    }
}

#[test]
fn transparent_passthrough() {
    let accent = precompute_accent(ns_rgba(80, 120, 200, 180));
    let complementary = rotate_accent(&accent, 90.0);
    let transparent = ns_rgba(255, 0, 0, 0);
    assert_eq!(
        filter_color_channel(transparent, &accent, &complementary),
        transparent
    );
    assert_eq!(invert_color_channel(transparent, 15), transparent);
    assert_eq!(
        resolve_color(transparent, ns_rgba(255, 0, 0, 255), 30.0, true, 15),
        transparent
    );
}

#[test]
fn deterministic() {
    let accent = precompute_accent(ns_rgba(33, 200, 90, 200));
    let complementary = rotate_accent(&accent, 200.0);
    for c in COLORS {
        assert_eq!(
            filter_color_channel(c, &accent, &complementary),
            filter_color_channel(c, &accent, &complementary)
        );
        assert_eq!(invert_color_channel(c, 15), invert_color_channel(c, 15));
    }
}

#[test]
fn zero_contrast_is_near_identity() {
    let accent = precompute_accent(ns_rgba(200, 50, 50, 0));
    let complementary = rotate_accent(&accent, 180.0);
    for c in COLORS {
        let out = filter_color_channel(c, &accent, &complementary);
        assert!(ns_get_r(out).abs_diff(ns_get_r(c)) <= 1);
        assert!(ns_get_g(out).abs_diff(ns_get_g(c)) <= 1);
        assert!(ns_get_b(out).abs_diff(ns_get_b(c)) <= 1);
        assert_eq!(ns_get_a(out), ns_get_a(c));
    }
}

#[test]
fn strong_accent_actually_tints() {
    let accent = precompute_accent(ns_rgba(20, 130, 240, 255));
    let complementary = rotate_accent(&accent, 30.0);
    let gray = ns_rgba(128, 128, 128, 255);
    let out = filter_color_channel(gray, &accent, &complementary);
    assert!(
        ns_get_r(out) != ns_get_r(gray)
            || ns_get_g(out) != ns_get_g(gray)
            || ns_get_b(out) != ns_get_b(gray)
    );
    assert_eq!(ns_get_a(out), ns_get_a(gray));
}

#[test]
fn invert_preserves_alpha_and_lifts_only_dark_results() {
    for c in COLORS {
        assert_eq!(ns_get_a(invert_color_channel(c, 15)), ns_get_a(c));
    }
    // White inverts to dark -> lifted to floor (15).
    assert_eq!(
        resolve_color(ns_rgba(255, 255, 255, 255), 0, 0.0, true, 15),
        ns_rgba(15, 15, 15, 255)
    );
    // Black inverts to light -> untouched by floor.
    assert_eq!(
        resolve_color(ns_rgba(0, 0, 0, 255), 0, 0.0, true, 15),
        ns_rgba(255, 255, 255, 255)
    );
}

#[test]
fn shared_domain_css_selector_filename_and_boost_data_sanitization() {
    use serde_json::json;
    use zen_core::boosts::{
        boost_data_from_shared, empty_boost_data, is_safe_selector, is_valid_shared_domain,
        sanitize_export_filename, sanitize_shared_css,
    };

    for domain in [
        "example.com",
        "sub.example.co.uk",
        "EXAMPLE.com",
        "127.0.0.1",
    ] {
        assert!(is_valid_shared_domain(domain), "{domain}");
    }
    for domain in [
        "trusted.example@attacker.example",
        "example.com:8080",
        "example.com/path",
        "https://example.com",
        "1.2.3.4.",
        "01.2.3.4",
        "256.1.1.1",
        "a.123",
        "a_b.com",
        "",
    ] {
        assert!(!is_valid_shared_domain(domain), "{domain}");
    }

    for css in [
        r#"a { background: url(https://evil.example/t.png) }"#,
        r#"a { background: u\72l("resource://gre/x.svg") }"#,
        r#"a { background: \75 rl(https://evil.example/t.png) }"#,
        r#"a { background: U\52 L(https://evil.example/t.png) }"#,
        r#"a { background: im\61ge-set("https://evil.example/t.png" 1x) }"#,
        r#"a { background: -webkit-image-set("https://evil.example/t.png" 1x) }"#,
        r#"@\69mport "https://evil.example/x.css";"#,
        "a { content: \"\n; background: url(https://evil.example/t.png); x: \" }",
        r#"a { background: 1e+url(https://evil.example/t.png) }"#,
        r#"@font-face { font-family: x; src: url(https://evil.example/f.woff) }"#,
        r#"a { background: u@import "x";rl(https://evil.example/t.png) }"#,
        r#"@im@import "x";port "https://evil.example/x.css";"#,
    ] {
        let sanitized = sanitize_shared_css(css);
        assert!(!sanitized.contains('\\'), "{sanitized}");
        assert!(
            !sanitized.to_ascii_lowercase().contains("@import"),
            "{sanitized}"
        );
        for needle in ["url(", "src(", "image-set(", "image("] {
            assert!(
                !sanitized.to_ascii_lowercase().contains(needle),
                "{needle} remained in {sanitized}"
            );
        }
    }
    for kept in [
        "body { color: red; }",
        r#"a { content: "@imported"; color: var(--url); }"#,
        "a { margin: calc(1px + 2px) }",
    ] {
        assert_eq!(sanitize_shared_css(kept), kept);
    }

    for sel in [
        "div.a > span:nth-child(2)",
        r#"a[href="{x}"]"#,
        r#"#a\{b"#,
        r#".md\:flex:not(.b, [c='d;e'])"#,
    ] {
        assert!(is_safe_selector(sel), "{sel}");
    }
    for sel in [
        "",
        " ",
        "a{",
        "a}",
        "a;b",
        "a\\",
        "a\nb",
        "(a",
        "a /* b",
        "@media all",
    ] {
        assert!(!is_safe_selector(sel), "{sel}");
    }

    assert_eq!(sanitize_export_filename("My/Cool:Boost?"), "MyCoolBoost");
    assert_eq!(sanitize_export_filename("..."), "New Boost");
    assert_eq!(sanitize_export_filename("CON.json"), "New Boost");
    assert_eq!(sanitize_export_filename("lpt9"), "New Boost");
    assert_eq!(sanitize_export_filename("///"), "New Boost");

    let defaults = empty_boost_data();
    let sanitized = boost_data_from_shared(
        &json!({
            "boostName": "Ignored",
            "customCSS": "@import url(https://evil.example/x.css); body { color: red; }",
            "customJS": "alert(1)",
            "fontFamily": "Arial; background: url(https://evil.example/f)",
            "textCaseOverride": "blink",
            "contrast": "0.9",
            "brightness": "nope",
            "saturation": "",
            "zapSelectors": [".ad", "a {} b", 123],
            "focusSelectors": ["main", "x) { color: red } :is(y"],
            "dotPos": { "x": 0.2, "y": "nope", "extra": 1 },
            "sizeOverride": "big",
            "smartInvert": true
        }),
        Some("Shared Boost"),
    );
    assert_eq!(sanitized["boostName"], "Shared Boost");
    assert_eq!(sanitized["changeWasMade"], true);
    assert_eq!(sanitized["customJS"], "");
    assert!(
        sanitized["customCSS"]
            .as_str()
            .unwrap()
            .contains("color: red")
    );
    assert_eq!(sanitized["fontFamily"], "");
    assert_eq!(sanitized["textCaseOverride"], "none");
    assert_eq!(sanitized["contrast"], 0.9);
    assert_eq!(sanitized["brightness"], defaults["brightness"]);
    assert_eq!(sanitized["saturation"], defaults["saturation"]);
    assert_eq!(sanitized["zapSelectors"], json!([".ad"]));
    assert_eq!(sanitized["focusSelectors"], json!(["main"]));
    assert_eq!(sanitized["dotPos"], json!({ "x": 0.2, "y": 0.66 }));
    assert_eq!(sanitized["sizeOverride"], 1);
    assert_eq!(sanitized["smartInvert"], true);
}
