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
