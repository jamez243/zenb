// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Workspace gradient, Oklab/Display-P3 color math, contrast, and text styles.
//! Mirrors `src/zen/spaces/ZenGradientGenerator.mjs`.

use serde::{Deserialize, Serialize};

pub const MIN_LAYER_ALPHA: f64 = 0.2;
pub const MAX_LAYER_ALPHA: f64 = 0.88;
pub const MIN_TRANSLUCENT_LAYER_ALPHA: f64 = 0.85;
pub const MIN_WINDOW_ALPHA: f64 = 0.35;
pub const MAX_WINDOW_ALPHA: f64 = 1.0;
pub const TEXT_OPACITY: f64 = 0.9;
pub const TEXT_TINT: f64 = 0.14;
pub const MAX_UNDERLAY_MIX: f64 = 0.18;
pub const GRADIENT_STOPS: usize = 12;
pub const GRADIENT_CHROMA: f64 = 0.0;
pub const GRADIENT_HUE_EASE: f64 = 0.0;
pub const BASE_GRADIENT_START: f64 = 0.0;
pub const BASE_GRADIENT_END: f64 = 0.75;
pub const OVERLAY_START: f64 = 0.0;
pub const OVERLAY_END: f64 = 1.0;
pub const OVERLAY_MAX_ALPHA: f64 = 0.9;
pub const OVERLAY_STRIPS: usize = 64;
pub const OVERLAY_ANGLE: i32 = 180;
pub const OVERLAY_REFERENCE_ASPECT: f64 = 16.0 / 10.0;
pub const DARK_UNDERLAY: [f64; 3] = [19.0, 19.0, 19.0];
pub const LIGHT_UNDERLAY: [f64; 3] = [255.0, 255.0, 255.0];
pub const SHADED_DARK_LUMINANCE: f64 = 0.1;
pub const CUSTOM_GRADIENT_ANGLE: i32 = -30;

#[inline]
fn round_js(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[inline]
fn clamp_unit(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

#[inline]
fn to_linear(c: f64) -> f64 {
    if c == 0.0 {
        return 0.0;
    }
    let a = c.abs();
    let val = if a <= 0.04045 {
        a / 12.92
    } else {
        ((a + 0.055) / 1.055).powf(2.4)
    };
    c.signum() * val
}

#[inline]
fn to_gamma(c: f64) -> f64 {
    if c == 0.0 {
        return 0.0;
    }
    let a = c.abs();
    let val = if a <= 0.003_130_8 {
        a * 12.92
    } else {
        1.055 * a.powf(1.0 / 2.4) - 0.055
    };
    c.signum() * val
}

#[inline]
fn srgb_to_linear(channel: f64) -> f64 {
    to_linear(channel / 255.0)
}

#[inline]
fn linear_to_srgb(c: f64) -> f64 {
    (to_gamma(c) * 255.0).clamp(0.0, 255.0)
}

pub fn rgb_to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);
    let l = (0.412_221_470_8 * lr + 0.536_332_536_3 * lg + 0.051_445_992_9 * lb).cbrt();
    let m = (0.211_903_498_2 * lr + 0.680_699_545_1 * lg + 0.107_396_956_6 * lb).cbrt();
    let s = (0.088_302_461_9 * lr + 0.281_718_837_6 * lg + 0.629_978_700_5 * lb).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

pub fn oklab_to_rgb([lab_l, lab_a, lab_b]: [f64; 3]) -> [f64; 3] {
    let l = (lab_l + 0.396_337_777_4 * lab_a + 0.215_803_757_3 * lab_b).powi(3);
    let m = (lab_l - 0.105_561_345_8 * lab_a - 0.063_854_172_8 * lab_b).powi(3);
    let s = (lab_l - 0.089_484_177_5 * lab_a - 1.291_485_548 * lab_b).powi(3);
    let lr = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let lg = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let lb = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s;
    [linear_to_srgb(lr), linear_to_srgb(lg), linear_to_srgb(lb)]
}

fn srgb_to_display_p3([red, green, blue]: [f64; 3]) -> [f64; 3] {
    let r = to_linear(red);
    let g = to_linear(green);
    let b = to_linear(blue);
    [
        to_gamma(0.822_462_1 * r + 0.177_538 * g),
        to_gamma(0.033_194_1 * r + 0.966_805_8 * g),
        to_gamma(0.017_082_7 * r + 0.072_397_4 * g + 0.910_519_9 * b),
    ]
}

fn display_p3_to_srgb([red, green, blue]: [f64; 3]) -> [f64; 3] {
    let r = to_linear(red);
    let g = to_linear(green);
    let b = to_linear(blue);
    [
        to_gamma(1.224_940_1 * r - 0.224_940_4 * g),
        to_gamma(-0.042_056_9 * r + 1.042_057_1 * g),
        to_gamma(-0.019_637_6 * r - 0.078_636_1 * g + 1.098_273_5 * b),
    ]
}

fn display_p3_luminance([r, g, b]: [f64; 3]) -> f64 {
    0.228_974_6 * to_linear(r) + 0.691_738_5 * to_linear(g) + 0.079_286_9 * to_linear(b)
}

fn unit_hue(r: f64, g: f64, b: f64) -> f64 {
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    if delta <= 0.000_01 {
        return 0.0;
    }
    let mut hue = if max == r {
        ((g - b) / delta) % 6.0
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    hue /= 6.0;
    if hue < 0.0 { hue + 1.0 } else { hue }
}

fn pure_hue(hue: f64) -> [f64; 3] {
    let sector = (hue * 6.0).floor() as i64;
    let f = hue * 6.0 - sector as f64;
    match sector.rem_euclid(6) {
        0 => [1.0, f, 0.0],
        1 => [1.0 - f, 1.0, 0.0],
        2 => [0.0, 1.0, f],
        3 => [0.0, 1.0 - f, 1.0],
        4 => [f, 0.0, 1.0],
        _ => [1.0, 0.0, 1.0 - f],
    }
}

fn unit_rgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    if delta <= 0.000_01 {
        return [0.0, 0.0, lightness];
    }
    let saturation = if lightness > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    [unit_hue(r, g, b), saturation, lightness]
}

fn unit_hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    if chroma <= 0.0 {
        return [lightness, lightness, lightness];
    }
    let floor = lightness - chroma / 2.0;
    pure_hue(hue).map(|ch| floor + ch * chroma)
}

pub fn shaded_dark_tone(rgb: [f64; 3]) -> [u8; 3] {
    let p3 = srgb_to_display_p3(rgb.map(|ch| ch / 255.0));
    let [hue, saturation, initial_lightness] = unit_rgb_to_hsl(p3);
    let mut lightness = initial_lightness;
    let lum_at = |value: f64| display_p3_luminance(unit_hsl_to_rgb(hue, saturation, value));
    if lum_at(lightness) > SHADED_DARK_LUMINANCE {
        let mut low = 0.0;
        let mut high = lightness;
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if lum_at(middle) < SHADED_DARK_LUMINANCE {
                low = middle;
            } else {
                high = middle;
            }
        }
        lightness = (low + high) / 2.0;
    }
    display_p3_to_srgb(unit_hsl_to_rgb(hue, saturation, lightness))
        .map(|ch| round_js(clamp_unit(ch) * 255.0) as u8)
}

pub fn mix_in_linear(rgb1: [f64; 3], rgb2: [f64; 3], t: f64) -> [f64; 3] {
    let mut out = [0.0; 3];
    for i in 0..3 {
        let a = srgb_to_linear(rgb1[i]);
        let b = srgb_to_linear(rgb2[i]);
        out[i] = linear_to_srgb(a + (b - a) * t);
    }
    out
}

pub fn mix_in_oklab(rgb1: [f64; 3], rgb2: [f64; 3], t: f64) -> [f64; 3] {
    let lab1 = rgb_to_oklab(rgb1);
    let lab2 = rgb_to_oklab(rgb2);
    oklab_to_rgb([
        lab1[0] + (lab2[0] - lab1[0]) * t,
        lab1[1] + (lab2[1] - lab1[1]) * t,
        lab1[2] + (lab2[2] - lab1[2]) * t,
    ])
}

fn wrap_pi(mut angle: f64) -> f64 {
    let two_pi = 2.0 * std::f64::consts::PI;
    while angle > std::f64::consts::PI {
        angle -= two_pi;
    }
    while angle < -std::f64::consts::PI {
        angle += two_pi;
    }
    angle
}

pub fn mix_base(rgb1: [f64; 3], rgb2: [f64; 3], t: f64, via: Option<[f64; 3]>) -> [f64; 3] {
    let lab1 = rgb_to_oklab(rgb1);
    let lab2 = rgb_to_oklab(rgb2);
    let plain = [
        lab1[0] + (lab2[0] - lab1[0]) * t,
        lab1[1] + (lab2[1] - lab1[1]) * t,
        lab1[2] + (lab2[2] - lab1[2]) * t,
    ];
    let c1 = lab1[1].hypot(lab1[2]);
    let c2 = lab2[1].hypot(lab2[2]);
    let h1 = lab1[2].atan2(lab1[1]);
    let h2 = lab2[2].atan2(lab2[1]);
    let mut dh = wrap_pi(h2 - h1);
    if let Some(via_rgb) = via {
        let lab_via = rgb_to_oklab(via_rgb);
        if lab_via[1].hypot(lab_via[2]) > 1e-4 {
            let to_via = wrap_pi(lab_via[2].atan2(lab_via[1]) - h1);
            let on_short_arc = if dh >= 0.0 {
                to_via >= 0.0 && to_via <= dh
            } else {
                to_via <= 0.0 && to_via >= dh
            };
            if !on_short_arc {
                let sign = if dh == 0.0 { 1.0 } else { dh.signum() };
                dh -= sign * 2.0 * std::f64::consts::PI;
            }
        }
    }
    let smooth = t * t * (3.0 - 2.0 * t);
    let eased = t + (smooth - t) * GRADIENT_HUE_EASE;
    let hue = if c1 < 1e-4 {
        h2
    } else if c2 < 1e-4 {
        h1
    } else {
        h1 + dh * eased
    };
    let chroma = c1 + (c2 - c1) * t;
    let vivid = [plain[0], chroma * hue.cos(), chroma * hue.sin()];
    oklab_to_rgb([
        plain[0] + (vivid[0] - plain[0]) * GRADIENT_CHROMA,
        plain[1] + (vivid[1] - plain[1]) * GRADIENT_CHROMA,
        plain[2] + (vivid[2] - plain[2]) * GRADIENT_CHROMA,
    ])
}

pub fn luminance(rgb: [f64; 3]) -> f64 {
    let a = rgb.map(|mut v| {
        v /= 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    a[0] * 0.2126 + a[1] * 0.7152 + a[2] * 0.0722
}

pub fn contrast_ratio(rgb1: [f64; 3], rgb2: [f64; 3]) -> f64 {
    let lum1 = luminance(rgb1);
    let lum2 = luminance(rgb2);
    let brightest = lum1.max(lum2);
    let darkest = lum1.min(lum2);
    (brightest + 0.05) / (darkest + 0.05)
}

pub fn blend_colors(rgb1: [f64; 3], rgb2: [f64; 3], percentage: f64) -> [u8; 3] {
    let p = percentage / 100.0;
    [
        round_js(rgb1[0] * p + rgb2[0] * (1.0 - p)) as u8,
        round_js(rgb1[1] * p + rgb2[1] * (1.0 - p)) as u8,
        round_js(rgb1[2] * p + rgb2[2] * (1.0 - p)) as u8,
    ]
}

fn hue_to_rgb(p: f64, q: f64, mut t: f64) -> f64 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    let (r, g, b) = if s == 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        (
            hue_to_rgb(p, q, h + 1.0 / 3.0),
            hue_to_rgb(p, q, h),
            hue_to_rgb(p, q, h - 1.0 / 3.0),
        )
    };
    [
        round_js(r * 255.0) as u8,
        round_js(g * 255.0) as u8,
        round_js(b * 255.0) as u8,
    ]
}

pub fn rgb_to_hsl(mut r: f64, mut g: f64, mut b: f64) -> [f64; 3] {
    r /= 255.0;
    g /= 255.0;
    b /= 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let l = (min + max) / 2.0;
    let s = if d == 0.0 {
        0.0
    } else {
        d / (1.0 - (2.0 * l - 1.0).abs())
    };
    [h * 60.0, s, l]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleColors {
    pub light: [u8; 3],
    pub dark: [u8; 3],
}

pub fn title_colors(accent: [f64; 3]) -> TitleColors {
    TitleColors {
        light: blend_colors(accent, [0.0, 0.0, 0.0], TEXT_TINT * 100.0),
        dark: blend_colors(accent, [255.0, 255.0, 255.0], TEXT_TINT * 100.0),
    }
}

pub fn accent_color_for_ui(accent: [f64; 3], is_dark_mode: bool, window_is_dark: bool) -> String {
    let [r, g, b] = accent;
    if is_dark_mode || (r == g && g == b) {
        return format!("rgb({}, {}, {})", r, g, b);
    }
    let [h, s, l] = rgb_to_hsl(r, g, b);
    let saturation = (s + 0.3).min(1.0);
    let target_lightness = if window_is_dark { 0.62 } else { 0.42 };
    let lightness = l * 0.4 + target_lightness * 0.6;
    let [nr, ng, nb] = hsl_to_rgb(h / 360.0, saturation, lightness);
    format!("rgb({nr}, {ng}, {nb})")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolbarTextStyles {
    #[serde(rename = "--toolbox-textcolor")]
    pub text_color: String,
    #[serde(rename = "--zen-theme-shaded-dark")]
    pub shaded_dark: String,
}

pub fn toolbar_text_styles(accent: [f64; 3], is_dark_mode: bool) -> ToolbarTextStyles {
    let titles = title_colors(accent);
    let [r, g, b] = if is_dark_mode {
        titles.dark
    } else {
        titles.light
    };
    let [sr, sg, sb] = shaded_dark_tone(accent);
    ToolbarTextStyles {
        text_color: format!("rgba({r}, {g}, {b}, {TEXT_OPACITY})"),
        shaded_dark: format!("rgb({sr}, {sg}, {sb})"),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientContext {
    pub is_dark_mode: bool,
    pub can_be_transparent: bool,
    pub allow_transparency_on_sidebar: bool,
    pub current_opacity: f64,
    pub min_opacity: f64,
    pub max_opacity: f64,
    #[serde(default)]
    pub dark_mode_bias: f64,
    #[serde(default)]
    pub use_system_colors: bool,
    #[serde(default)]
    pub platform: String,
}

impl GradientContext {
    fn layer_intensity(&self) -> f64 {
        let range = self.max_opacity - self.min_opacity;
        if range == 0.0 {
            1.0
        } else {
            ((self.current_opacity - self.min_opacity) / range).clamp(0.0, 1.0)
        }
    }

    fn layer_alpha(&self) -> f64 {
        let t = self.layer_intensity();
        MIN_LAYER_ALPHA + (MAX_LAYER_ALPHA - MIN_LAYER_ALPHA) * t * t
    }

    fn translucent_layer_alpha(&self) -> f64 {
        let t = self.layer_intensity();
        MIN_TRANSLUCENT_LAYER_ALPHA + (MAX_LAYER_ALPHA - MIN_TRANSLUCENT_LAYER_ALPHA) * t * t
    }

    fn window_alpha(&self) -> f64 {
        let t = self.layer_intensity();
        MIN_WINDOW_ALPHA + (MAX_WINDOW_ALPHA - MIN_WINDOW_ALPHA) * t * t
    }

    fn underlay(&self) -> [f64; 3] {
        if self.is_dark_mode {
            DARK_UNDERLAY
        } else {
            LIGHT_UNDERLAY
        }
    }

    fn underlay_mix(&self) -> f64 {
        let t = self.layer_intensity();
        MAX_UNDERLAY_MIX * t * t
    }

    fn is_translucent(&self, for_toolbar: bool) -> bool {
        if for_toolbar {
            self.allow_transparency_on_sidebar
        } else {
            self.can_be_transparent
        }
    }

    fn paint_alpha(&self, for_toolbar: bool) -> f64 {
        if self.is_translucent(for_toolbar) {
            self.translucent_layer_alpha()
        } else {
            self.layer_alpha()
        }
    }

    fn with_underlay(&self, rgb: [f64; 3]) -> [f64; 3] {
        let mix = self.underlay_mix();
        if mix == 0.0 {
            return rgb;
        }
        let u = self.underlay();
        [
            rgb[0] * (1.0 - mix) + u[0] * mix,
            rgb[1] * (1.0 - mix) + u[1] * mix,
            rgb[2] * (1.0 - mix) + u[2] * mix,
        ]
    }

    fn composite_exact(&self, rgb: [f64; 3], alpha: f64) -> [f64; 3] {
        let u = self.underlay();
        [
            rgb[0] * alpha + u[0] * (1.0 - alpha),
            rgb[1] * alpha + u[1] * (1.0 - alpha),
            rgb[2] * alpha + u[2] * (1.0 - alpha),
        ]
    }

    fn composite_over_underlay(&self, rgb: [f64; 3], alpha: f64) -> [u8; 3] {
        self.composite_exact(rgb, alpha)
            .map(|ch| round_js(ch).clamp(0.0, 255.0) as u8)
    }

    fn paint(&self, rgb: [f64; 3], for_toolbar: bool) -> [f64; 3] {
        self.composite_exact(self.with_underlay(rgb), self.paint_alpha(for_toolbar))
    }

    fn color_stop(&self, rgb: [f64; 3], for_toolbar: bool, alpha_scale: f64) -> String {
        let [r, g, b] =
            self.composite_over_underlay(self.with_underlay(rgb), self.paint_alpha(for_toolbar));
        if self.is_translucent(for_toolbar) {
            let alpha = self.window_alpha() * alpha_scale;
            return format!("rgba({r}, {g}, {b}, {alpha})");
        }
        if alpha_scale == 1.0 {
            format!("rgb({r}, {g}, {b})")
        } else {
            format!("rgba({r}, {g}, {b}, {alpha_scale})")
        }
    }

    fn solve_overlay_stop(
        &self,
        base: [f64; 3],
        overlay: [f64; 3],
        t: f64,
        for_toolbar: bool,
    ) -> ([f64; 3], f64) {
        let under = self.paint(base, for_toolbar);
        let target = self.paint(
            mix_in_linear(base, overlay, t * OVERLAY_MAX_ALPHA),
            for_toolbar,
        );
        let mut alpha = t * OVERLAY_MAX_ALPHA;
        for ch in 0..3 {
            let u = under[ch];
            let v = target[ch];
            if v < u && u > 0.0 {
                alpha = alpha.max((u - v) / u);
            } else if v > u && u < 255.0 {
                alpha = alpha.max((v - u) / (255.0 - u));
            }
        }
        alpha = alpha.min(1.0);
        let color = [0, 1, 2]
            .map(|ch| ((target[ch] - under[ch] * (1.0 - alpha)) / alpha).clamp(0.0, 255.0));
        (color, alpha)
    }

    fn painted_stop(&self, rgb: [f64; 3], alpha: f64, for_toolbar: bool) -> String {
        let value = if self.is_translucent(for_toolbar) {
            self.window_alpha() * alpha
        } else {
            alpha
        };
        format!(
            "rgba({:.2}, {:.2}, {:.2}, {:.4})",
            rgb[0], rgb[1], rgb[2], value
        )
    }
}

pub fn should_be_dark_mode(accent: [f64; 3], ctx: &GradientContext) -> bool {
    if ctx.use_system_colors {
        return ctx.is_dark_mode;
    }
    let bg = if ctx.can_be_transparent {
        accent
    } else {
        ctx.composite_over_underlay(accent, ctx.layer_alpha())
            .map(f64::from)
    };
    let titles = title_colors(accent);
    let bias = if ctx.can_be_transparent {
        ctx.dark_mode_bias
    } else {
        0.0
    };
    let dark_text =
        blend_colors(titles.dark.map(f64::from), bg, TEXT_OPACITY * 100.0).map(f64::from);
    let light_text = blend_colors(
        titles.light.map(f64::from),
        bg,
        (TEXT_OPACITY - bias) * 100.0,
    )
    .map(f64::from);
    contrast_ratio(bg, dark_text) > contrast_ratio(bg, light_text)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientColor {
    #[serde(default)]
    pub rgb: Option<[f64; 3]>,
    #[serde(default)]
    pub custom: Option<String>,
    #[serde(default)]
    pub is_primary: bool,
    #[serde(default)]
    pub is_custom: bool,
}

fn base_mix_at(u: f64, v: f64) -> f64 {
    let tan = 1.0 / OVERLAY_REFERENCE_ASPECT;
    let dx = 1.0_f64.min(1.0 / tan);
    let dy = 1.0_f64.min(tan);
    let ax = 0.5 - dx / 2.0;
    let ay = 0.5 - dy / 2.0;
    let t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((t - BASE_GRADIENT_START) / (BASE_GRADIENT_END - BASE_GRADIENT_START)).clamp(0.0, 1.0)
}

fn single_rgb_color(color: &GradientColor, for_toolbar: bool, ctx: &GradientContext) -> String {
    if color.is_custom {
        return color.custom.clone().unwrap_or_default();
    }
    ctx.color_stop(color.rgb.unwrap_or([0.0, 0.0, 0.0]), for_toolbar, 1.0)
}

pub fn build_gradient(
    colors: &[GradientColor],
    for_toolbar: bool,
    ctx: &GradientContext,
) -> String {
    if colors.is_empty() {
        if for_toolbar {
            let opacity = if ctx.allow_transparency_on_sidebar {
                "0.6"
            } else {
                "1"
            };
            return if ctx.is_dark_mode {
                format!("rgba(23, 23, 26, {opacity})")
            } else {
                format!("rgba(240, 240, 244, {opacity})")
            };
        }
        if ctx.can_be_transparent {
            if ctx.is_dark_mode {
                return "rgba(0, 0, 0, 0.4)".to_owned();
            }
            return if ctx.platform == "linux" {
                "rgba(255, 255, 255, 0.4)".to_owned()
            } else {
                "transparent".to_owned()
            };
        }
        return if ctx.is_dark_mode {
            "#131313".to_owned()
        } else {
            "#e9e9e9".to_owned()
        };
    }

    if colors.len() == 1 {
        return single_rgb_color(&colors[0], for_toolbar, ctx);
    }

    if colors.iter().any(|c| c.is_custom) {
        let last = (colors.len() - 1) as f64;
        let stops: Vec<String> = colors
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let position = (i as f64 / last) * 100.0;
                format!("{} {position}%", single_rgb_color(c, for_toolbar, ctx))
            })
            .collect();
        return format!(
            "linear-gradient({CUSTOM_GRADIENT_ANGLE}deg, {})",
            stops.join(", ")
        );
    }

    let mut ordered: Vec<&GradientColor> = colors.iter().collect();
    ordered.sort_by_key(|c| !c.is_primary);
    let rgbs: Vec<[f64; 3]> = ordered
        .iter()
        .map(|c| c.rgb.unwrap_or([0.0, 0.0, 0.0]))
        .collect();
    let via = rgbs.get(2).copied();

    let mut base_stops = Vec::with_capacity(GRADIENT_STOPS);
    for i in 0..GRADIENT_STOPS {
        let position = i as f64 / (GRADIENT_STOPS - 1) as f64;
        let mixed = mix_base(
            rgbs[0],
            rgbs[1],
            ((position - BASE_GRADIENT_START) / (BASE_GRADIENT_END - BASE_GRADIENT_START))
                .clamp(0.0, 1.0),
            via,
        );
        let color = ctx.color_stop(mixed, for_toolbar, 1.0);
        base_stops.push(format!(
            "{color} calc(var(--zen-gradient-base-start) + {position} * var(--zen-gradient-base-span))"
        ));
    }

    let mut layers = Vec::with_capacity(if rgbs.len() > 2 {
        OVERLAY_STRIPS + 1
    } else {
        1
    });

    if rgbs.len() > 2 {
        let width = format!("round(up, var(--zen-gradient-width) / {OVERLAY_STRIPS}, 1px)");
        for i in 0..OVERLAY_STRIPS {
            let u = (i as f64 + 0.5) / OVERLAY_STRIPS as f64;
            let mut stops = Vec::with_capacity(GRADIENT_STOPS);
            stops.push(format!("transparent {}%", OVERLAY_START * 100.0));
            for j in 1..GRADIENT_STOPS {
                let t = j as f64 / (GRADIENT_STOPS - 1) as f64;
                let v = OVERLAY_START + t * (OVERLAY_END - OVERLAY_START);
                let base = mix_base(rgbs[0], rgbs[1], base_mix_at(u, v), Some(rgbs[2]));
                let (color, alpha) = ctx.solve_overlay_stop(base, rgbs[2], t, for_toolbar);
                stops.push(format!(
                    "{} {:.1}%",
                    ctx.painted_stop(color, alpha, for_toolbar),
                    v * 100.0
                ));
            }
            layers.push(format!(
                "linear-gradient({OVERLAY_ANGLE}deg, {}) calc({i} * {width}) 0 / {width} 100% no-repeat",
                stops.join(", ")
            ));
        }
    }

    layers.push(format!(
        "linear-gradient(var(--zen-gradient-base-angle), {}) 0 0 / 100% 100% no-repeat",
        base_stops.join(", ")
    ));
    layers.join(", ")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

const LINE_PATH: &str = "M 51.373 27.395 L 367.037 27.395";
const SINE_PATH: &str = "M 51.373 27.395 C 60.14 -8.503 68.906 -8.503 77.671 27.395 C 86.438 63.293 95.205 63.293 103.971 27.395 C 112.738 -8.503 121.504 -8.503 130.271 27.395 C 139.037 63.293 147.803 63.293 156.57 27.395 C 165.335 -8.503 174.101 -8.503 182.868 27.395 C 191.634 63.293 200.4 63.293 209.167 27.395 C 217.933 -8.503 226.7 -8.503 235.467 27.395 C 244.233 63.293 252.999 63.293 261.765 27.395 C 270.531 -8.503 279.297 -8.503 288.064 27.395 C 296.83 63.293 305.596 63.293 314.363 27.395 C 323.13 -8.503 331.896 -8.503 340.662 27.395 M 314.438 27.395 C 323.204 -8.503 331.97 -8.503 340.737 27.395 C 349.503 63.293 358.27 63.293 367.037 27.395";

const SINE_SEGMENTS: &[SineSegment] = &[
    SineSegment::Move {
        x: 51.373,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 60.14,
        y1: -8.503,
        x2: 68.906,
        y2: -8.503,
        x: 77.671,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 86.438,
        y1: 63.293,
        x2: 95.205,
        y2: 63.293,
        x: 103.971,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 112.738,
        y1: -8.503,
        x2: 121.504,
        y2: -8.503,
        x: 130.271,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 139.037,
        y1: 63.293,
        x2: 147.803,
        y2: 63.293,
        x: 156.57,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 165.335,
        y1: -8.503,
        x2: 174.101,
        y2: -8.503,
        x: 182.868,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 191.634,
        y1: 63.293,
        x2: 200.4,
        y2: 63.293,
        x: 209.167,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 217.933,
        y1: -8.503,
        x2: 226.7,
        y2: -8.503,
        x: 235.467,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 244.233,
        y1: 63.293,
        x2: 252.999,
        y2: 63.293,
        x: 261.765,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 270.531,
        y1: -8.503,
        x2: 279.297,
        y2: -8.503,
        x: 288.064,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 296.83,
        y1: 63.293,
        x2: 305.596,
        y2: 63.293,
        x: 314.363,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 323.13,
        y1: -8.503,
        x2: 331.896,
        y2: -8.503,
        x: 340.662,
        y: 27.395,
    },
    SineSegment::Move {
        x: 314.438,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 323.204,
        y1: -8.503,
        x2: 331.97,
        y2: -8.503,
        x: 340.737,
        y: 27.395,
    },
    SineSegment::Cubic {
        x1: 349.503,
        y1: 63.293,
        x2: 358.27,
        y2: 63.293,
        x: 367.037,
        y: 27.395,
    },
];

enum SineSegment {
    Move {
        x: f64,
        y: f64,
    },
    Cubic {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x: f64,
        y: f64,
    },
}

pub fn hsb_to_rgb(hue: f64, saturation: f64, brightness: f64) -> [i64; 3] {
    let c = brightness * saturation;
    let x = c * (1.0 - (((hue / 60.0) % 2.0) - 1.0).abs());
    let m = brightness - c;
    let sector = ((((hue % 360.0) + 360.0) % 360.0) / 60.0).floor() as usize % 6;
    let (r, g, b) = match sector {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        round_js((r + m) * 255.0) as i64,
        round_js((g + m) * 255.0) as i64,
        round_js((b + m) * 255.0) as i64,
    ]
}

pub fn hex_to_rgb(hex: &str) -> Result<[i64; 3], &'static str> {
    let stripped = hex.strip_prefix('#').unwrap_or(hex);
    let expanded = if stripped.len() == 3 {
        let mut s = String::with_capacity(6);
        for ch in stripped.chars() {
            s.push(ch);
            s.push(ch);
        }
        s
    } else {
        stripped.to_owned()
    };
    if expanded.len() < 6 {
        return Err("invalid hex color");
    }
    let r = i64::from_str_radix(&expanded[0..2], 16).map_err(|_| "invalid hex color")?;
    let g = i64::from_str_radix(&expanded[2..4], 16).map_err(|_| "invalid hex color")?;
    let b = i64::from_str_radix(&expanded[4..6], 16).map_err(|_| "invalid hex color")?;
    Ok([r, g, b])
}

pub fn calculate_initial_position([r, g, b]: [f64; 3]) -> Point {
    let width = 364.0;
    let center_x = width / 2.0;
    let center_y = width / 2.0;
    let radius = width / 2.0;
    let [hue, saturation, _] = rgb_to_hsl(r, g, b);
    let angle = (hue / 360.0) * 2.0 * std::f64::consts::PI;
    let normalized_saturation = saturation / 100.0;
    Point {
        x: center_x + radius * normalized_saturation * angle.cos(),
        y: center_y + radius * normalized_saturation * angle.sin(),
    }
}

pub fn primary_color_index(is_primary: &[bool]) -> Option<usize> {
    if let Some(idx) = is_primary.iter().position(|&flag| flag) {
        return Some(idx);
    }
    (!is_primary.is_empty()).then_some(is_primary.len() / 2)
}

fn clean_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

pub fn interpolate_wave_path(progress: f64) -> String {
    if progress <= 0.001 {
        return LINE_PATH.to_owned();
    }
    if progress >= 0.999 {
        return SINE_PATH.to_owned();
    }
    let reference_y = 27.3;
    let mut parts = Vec::with_capacity(SINE_SEGMENTS.len());
    for seg in SINE_SEGMENTS {
        match *seg {
            SineSegment::Move { x, y } => {
                let iy = clean_zero(reference_y + (y - reference_y) * progress);
                parts.push(format!("M {} {iy}", clean_zero(x)));
            }
            SineSegment::Cubic {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let iy1 = clean_zero(reference_y + (y1 - reference_y) * progress);
                let iy2 = clean_zero(reference_y + (y2 - reference_y) * progress);
                let iy = clean_zero(reference_y + (y - reference_y) * progress);
                parts.push(format!(
                    "C {} {iy1} {} {iy2} {} {iy}",
                    clean_zero(x1),
                    clean_zero(x2),
                    clean_zero(x)
                ));
            }
        }
    }
    parts.join(" ")
}

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[test]
    fn converts_hsl_hsb_hex_initial_pos_primary_and_wave() {
        assert_eq!(hsl_to_rgb(0.0, 1.0, 0.5), [255, 0, 0]);
        assert_eq!(hsl_to_rgb(0.0, 0.0, 0.5), [128, 128, 128]);
        let [h, s, l] = rgb_to_hsl(255.0, 0.0, 0.0);
        assert!((h - 0.0).abs() < 1e-9);
        assert!((s - 1.0).abs() < 1e-9);
        assert!((l - 0.5).abs() < 1e-9);
        assert_eq!(hsb_to_rgb(120.0, 1.0, 1.0), [0, 255, 0]);
        assert_eq!(hex_to_rgb("#abc"), Ok([0xaa, 0xbb, 0xcc]));
        assert_eq!(hex_to_rgb("102030"), Ok([0x10, 0x20, 0x30]));
        assert!(hex_to_rgb("#12").is_err());

        let pos = calculate_initial_position([255.0, 0.0, 0.0]);
        assert!((pos.x - 183.82).abs() < 0.01);
        assert!((pos.y - 182.0).abs() < 0.01);

        assert_eq!(primary_color_index(&[]), None);
        assert_eq!(primary_color_index(&[false, true, false]), Some(1));
        assert_eq!(primary_color_index(&[false, false, false]), Some(1));

        assert_eq!(interpolate_wave_path(0.0), LINE_PATH);
        assert_eq!(interpolate_wave_path(0.0005), LINE_PATH);
        assert_eq!(interpolate_wave_path(0.9995), SINE_PATH);
        assert_eq!(interpolate_wave_path(1.0), SINE_PATH);
        let mid = interpolate_wave_path(0.5);
        assert!(mid.starts_with("M 51.373 "));
        assert!(mid.contains(" C 60.14 "));
    }
}
