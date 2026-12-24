// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Boosts Oklab duotone tinting and luminance-preserving inversion.
//! Mirrors `src/zen/boosts/nsZenBoostsColorFilter.cpp` using Gecko `nscolor`
//! packing (`0xAABBGGRR`).

use std::sync::OnceLock;

const INV_255: f32 = 1.0 / 255.0;

#[inline]
pub const fn ns_get_r(c: u32) -> u8 {
    (c & 0xff) as u8
}

#[inline]
pub const fn ns_get_g(c: u32) -> u8 {
    ((c >> 8) & 0xff) as u8
}

#[inline]
pub const fn ns_get_b(c: u32) -> u8 {
    ((c >> 16) & 0xff) as u8
}

#[inline]
pub const fn ns_get_a(c: u32) -> u8 {
    ((c >> 24) & 0xff) as u8
}

#[inline]
pub const fn ns_rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) | ((a as u32) << 24)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccentOklab {
    pub accent_ns: u32,
    pub acc_l: f32,
    pub acc_a: f32,
    pub acc_b: f32,
    pub contrast_factor: f32,
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c * (1.0 / 12.92)
    } else {
        ((c + 0.055) * (1.0 / 1.055)).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn fast_cbrt(x: f32) -> f32 {
    if x == 0.0 {
        return 0.0;
    }
    let a = x.abs();
    let i = a.to_bits() / 3 + 0x2a50_4a2e;
    let mut y = f32::from_bits(i);
    y = (2.0 * y + a / (y * y)) * (1.0 / 3.0);
    y = (2.0 * y + a / (y * y)) * (1.0 / 3.0);
    if x < 0.0 { -y } else { y }
}

fn srgb_to_linear8(channel: u8) -> f32 {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            *slot = srgb_to_linear(i as f32 * INV_255);
        }
        t
    });
    table[channel as usize]
}

pub fn precompute_accent(accent_ns: u32) -> AccentOklab {
    let lr = srgb_to_linear8(ns_get_r(accent_ns));
    let lg = srgb_to_linear8(ns_get_g(accent_ns));
    let lb = srgb_to_linear8(ns_get_b(accent_ns));

    let l_ = fast_cbrt(0.41222147 * lr + 0.53633254 * lg + 0.051445994 * lb);
    let m_ = fast_cbrt(0.2119035 * lr + 0.6806995 * lg + 0.10739696 * lb);
    let s_ = fast_cbrt(0.08830246 * lr + 0.28171885 * lg + 0.6299787 * lb);

    AccentOklab {
        accent_ns,
        acc_l: 0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_,
        acc_a: 1.9779985 * l_ - 2.4285922 * m_ + 0.4505937 * s_,
        acc_b: 0.025904037 * l_ + 0.78277177 * m_ - 0.80867577 * s_,
        contrast_factor: ns_get_a(accent_ns) as f32 * INV_255,
    }
}

pub fn rotate_accent(base: &AccentOklab, rotation_deg: f32) -> AccentOklab {
    let angle = rotation_deg * (std::f32::consts::PI / 180.0);
    let cos_r = angle.cos();
    let sin_r = angle.sin();
    AccentOklab {
        accent_ns: base.accent_ns,
        acc_l: base.acc_l,
        acc_a: base.acc_a * cos_r - base.acc_b * sin_r,
        acc_b: base.acc_a * sin_r + base.acc_b * cos_r,
        contrast_factor: base.contrast_factor,
    }
}

pub fn filter_color_channel(
    original: u32,
    accent: &AccentOklab,
    complementary: &AccentOklab,
) -> u32 {
    let alpha = ns_get_a(original);
    if alpha == 0 {
        return original;
    }

    let blend_factor = ns_get_a(accent.accent_ns) as f32 * INV_255;

    let lr = srgb_to_linear8(ns_get_r(original));
    let lg = srgb_to_linear8(ns_get_g(original));
    let lb = srgb_to_linear8(ns_get_b(original));

    let l_ = fast_cbrt(0.41222147 * lr + 0.53633254 * lg + 0.051445994 * lb);
    let m_ = fast_cbrt(0.2119035 * lr + 0.6806995 * lg + 0.10739696 * lb);
    let s_ = fast_cbrt(0.08830246 * lr + 0.28171885 * lg + 0.6299787 * lb);

    let orig_l = 0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_;
    let orig_a = 1.9779985 * l_ - 2.4285922 * m_ + 0.4505937 * s_;
    let orig_b = 0.025904037 * l_ + 0.78277177 * m_ - 0.80867577 * s_;

    const PIVOT: f32 = 0.5;
    let half_width = (0.5 - blend_factor * 0.45).clamp(0.05, 0.5);
    let mut t = ((orig_l - (PIVOT - half_width)) / (2.0 * half_width)).clamp(0.0, 1.0);
    t = t * t * (3.0 - 2.0 * t);

    let sel_a = accent.acc_a + (complementary.acc_a - accent.acc_a) * t;
    let sel_b = accent.acc_b + (complementary.acc_b - accent.acc_b) * t;
    let sel_l = accent.acc_l + (complementary.acc_l - accent.acc_l) * t;
    let sel_contrast =
        accent.contrast_factor + (complementary.contrast_factor - accent.contrast_factor) * t;

    let b_a = orig_a + (sel_a - orig_a) * blend_factor;
    let b_b = orig_b + (sel_b - orig_b) * blend_factor;

    let lum_delta = sel_l - orig_l;
    let f_l = orig_l + lum_delta * (blend_factor * sel_contrast * 0.5);

    let rot_angle = (if lum_delta > 0.0 { -1.0 } else { 1.0 }) * blend_factor * sel_contrast * 0.25;
    let cos_r = rot_angle.cos();
    let sin_r = rot_angle.sin();
    let f_a = b_a * cos_r - b_b * sin_r;
    let f_b = b_a * sin_r + b_b * cos_r;

    let fl_ = f_l + 0.39633778 * f_a + 0.21580376 * f_b;
    let fm_ = f_l - 0.105561346 * f_a - 0.06385417 * f_b;
    let fs_ = f_l - 0.08948418 * f_a - 1.2914855 * f_b;

    let fl = fl_ * fl_ * fl_;
    let fm = fm_ * fm_ * fm_;
    let fs = fs_ * fs_ * fs_;

    let r_f = 4.0767417 * fl - 3.3077116 * fm + 0.23096993 * fs;
    let g_f = -1.268438 * fl + 2.6097574 * fm - 0.3413194 * fs;
    let b_f = -0.0041960863 * fl - 0.7034186 * fm + 1.7076147 * fs;

    ns_rgba(
        (linear_to_srgb(r_f) * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        (linear_to_srgb(g_f) * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        (linear_to_srgb(b_f) * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        alpha,
    )
}

pub fn invert_color_channel(color: u32, floor: u8) -> u32 {
    let r = ns_get_r(color) as u32;
    let g = ns_get_g(color) as u32;
    let b = ns_get_b(color) as u32;
    let a = ns_get_a(color);
    if a == 0 {
        return color;
    }

    let r_inv = 255 - r;
    let g_inv = 255 - g;
    let b_inv = 255 - b;

    let max = r_inv.max(g_inv).max(b_inv);
    let min = r_inv.min(g_inv).min(b_inv);
    let sum = max + min;

    let r_shifted = sum - r_inv;
    let g_shifted = sum - g_inv;
    let b_shifted = sum - b_inv;

    let luma = (r_shifted * 54 + g_shifted * 183 + b_shifted * 19) >> 8;
    if luma > 127 {
        return ns_rgba(r_shifted as u8, g_shifted as u8, b_shifted as u8, a);
    }

    let floor = floor as u32;
    let range = 255 - floor;
    let lift = |c: u32| (floor + (c * range) / 255) as u8;
    ns_rgba(lift(r_shifted), lift(g_shifted), lift(b_shifted), a)
}

pub fn resolve_color(original: u32, accent: u32, rotation: f32, invert: bool, floor: u8) -> u32 {
    if ns_get_a(original) == 0 {
        return original;
    }
    let mut color = original;
    if accent != 0 {
        let base = precompute_accent(accent);
        let complementary = rotate_accent(&base, rotation);
        color = filter_color_channel(color, &base, &complementary);
    }
    if invert {
        color = invert_color_channel(color, floor);
    }
    color
}
