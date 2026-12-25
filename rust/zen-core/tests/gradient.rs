// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use zen_core::gradient::{
    GradientColor, GradientContext, SHADED_DARK_LUMINANCE, accent_color_for_ui, blend_colors,
    build_gradient, contrast_ratio, hsl_to_rgb, luminance, mix_base, mix_in_linear, mix_in_oklab,
    oklab_to_rgb, rgb_to_hsl, rgb_to_oklab, shaded_dark_tone, should_be_dark_mode, title_colors,
    toolbar_text_styles,
};

fn base_ctx() -> GradientContext {
    GradientContext {
        is_dark_mode: false,
        can_be_transparent: false,
        allow_transparency_on_sidebar: false,
        current_opacity: 0.5,
        min_opacity: 0.0,
        max_opacity: 1.0,
        dark_mode_bias: 0.5,
        use_system_colors: false,
        platform: "linux".to_owned(),
    }
}

#[test]
fn oklab_round_trip_and_mixers() {
    let red = [220.0, 50.0, 80.0];
    let round = oklab_to_rgb(rgb_to_oklab(red));
    for i in 0..3 {
        assert!((round[i] - red[i]).abs() < 0.05);
    }
    let blue = [30.0, 80.0, 220.0];
    let lin = mix_in_linear(red, blue, 0.5);
    let ok = mix_in_oklab(red, blue, 0.5);
    let base = mix_base(red, blue, 0.5, Some([50.0, 200.0, 90.0]));
    assert!(lin[0] > 100.0 && lin[2] > 100.0);
    assert!((ok[0] - base[0]).abs() < 1e-9);
    assert_eq!(mix_in_linear(red, blue, 0.0).map(|v| v.round()), red);
}

#[test]
fn shaded_dark_tone_caps_luminance_and_styles_toolbar() {
    let tone = shaded_dark_tone([240.0, 200.0, 180.0]);
    assert!(luminance(tone.map(f64::from)) < SHADED_DARK_LUMINANCE + 0.05);
    let styles = toolbar_text_styles([120.0, 40.0, 200.0], true);
    assert!(styles.text_color.starts_with("rgba("));
    assert!(styles.shaded_dark.starts_with("rgb("));
    let titles = title_colors([100.0, 100.0, 100.0]);
    assert_eq!(
        titles.light,
        blend_colors([100.0, 100.0, 100.0], [0.0, 0.0, 0.0], 14.0)
    );
    assert_eq!(
        titles.dark,
        blend_colors([100.0, 100.0, 100.0], [255.0, 255.0, 255.0], 14.0)
    );
}

#[test]
fn contrast_hsl_and_accent_color_for_ui() {
    assert!((contrast_ratio([0.0, 0.0, 0.0], [255.0, 255.0, 255.0]) - 21.0).abs() < 1e-6);
    assert_eq!(
        accent_color_for_ui([120.0, 120.0, 120.0], false, false),
        "rgb(120, 120, 120)"
    );
    assert_eq!(
        accent_color_for_ui([120.0, 40.0, 200.0], true, true),
        "rgb(120, 40, 200)"
    );
    let [h, s, l] = rgb_to_hsl(120.0, 40.0, 200.0);
    let round = hsl_to_rgb(h / 360.0, s, l);
    assert_eq!(round, [120, 40, 200]);
    let ui_light = accent_color_for_ui([120.0, 40.0, 200.0], false, false);
    assert!(ui_light.starts_with("rgb("));
    assert_ne!(ui_light, "rgb(120, 40, 200)");
}

#[test]
fn builds_empty_single_custom_two_and_three_color_gradients() {
    let mut ctx = base_ctx();
    assert_eq!(build_gradient(&[], false, &ctx), "#e9e9e9");
    ctx.is_dark_mode = true;
    assert_eq!(build_gradient(&[], false, &ctx), "#131313");
    assert_eq!(build_gradient(&[], true, &ctx), "rgba(23, 23, 26, 1)");
    ctx.can_be_transparent = true;
    ctx.is_dark_mode = false;
    assert_eq!(build_gradient(&[], false, &ctx), "rgba(255, 255, 255, 0.4)");
    ctx.platform = "macosx".to_owned();
    assert_eq!(build_gradient(&[], false, &ctx), "transparent");

    ctx.can_be_transparent = false;
    assert!(!should_be_dark_mode([20.0, 20.0, 20.0], &ctx));
    ctx.current_opacity = 1.0;
    assert!(should_be_dark_mode([20.0, 20.0, 20.0], &ctx));
    assert!(!should_be_dark_mode([245.0, 245.0, 245.0], &ctx));
    ctx.current_opacity = 0.5;
    ctx.use_system_colors = true;
    ctx.is_dark_mode = true;
    assert!(should_be_dark_mode([245.0, 245.0, 245.0], &ctx));

    let single = build_gradient(
        &[GradientColor {
            rgb: Some([100.0, 150.0, 200.0]),
            custom: None,
            is_primary: true,
            is_custom: false,
        }],
        false,
        &ctx,
    );
    assert!(single.starts_with("rgb("));

    let custom = build_gradient(
        &[
            GradientColor {
                rgb: None,
                custom: Some("#112233".to_owned()),
                is_primary: true,
                is_custom: true,
            },
            GradientColor {
                rgb: None,
                custom: Some("#445566".to_owned()),
                is_primary: false,
                is_custom: true,
            },
        ],
        false,
        &ctx,
    );
    assert_eq!(custom, "linear-gradient(-30deg, #112233 0%, #445566 100%)");

    let three = build_gradient(
        &[
            GradientColor {
                rgb: Some([220.0, 50.0, 80.0]),
                custom: None,
                is_primary: false,
                is_custom: false,
            },
            GradientColor {
                rgb: Some([30.0, 80.0, 220.0]),
                custom: None,
                is_primary: true,
                is_custom: false,
            },
            GradientColor {
                rgb: Some([50.0, 200.0, 120.0]),
                custom: None,
                is_primary: false,
                is_custom: false,
            },
        ],
        false,
        &ctx,
    );
    assert_eq!(three.matches("linear-gradient(180deg,").count(), 64);
    assert!(three.contains("var(--zen-gradient-base-angle)"));
}
