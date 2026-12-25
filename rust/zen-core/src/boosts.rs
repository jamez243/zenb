// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Boosts Oklab duotone tinting and luminance-preserving inversion.
//! Mirrors `src/zen/boosts/nsZenBoostsColorFilter.cpp` using Gecko `nscolor`
//! packing (`0xAABBGGRR`).

use std::sync::OnceLock;

use serde_json::{Value, json};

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

fn is_ascii_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_js_space_or_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == '_'
        || c.is_whitespace()
        || matches!(c, ',' | '\'' | '"' | '-')
}

/// Validates that `domain` is a bare host matching `ZenBoostsManager.isValidSharedDomain`.
pub fn is_valid_shared_domain(domain: &str) -> bool {
    if domain.is_empty()
        || domain.len() > 253
        || !domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return false;
    }
    let lower = domain.to_ascii_lowercase();
    let mut parts: Vec<&str> = lower.split('.').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    let Some(last) = parts.last() else {
        return true;
    };
    let ends_in_number = !last.is_empty()
        && (last.bytes().all(|b| b.is_ascii_digit())
            || last
                .strip_prefix("0x")
                .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit())));
    if !ends_in_number {
        return true;
    }
    if lower.ends_with('.') {
        return false;
    }
    let octets: Vec<&str> = lower.split('.').collect();
    if octets.len() != 4 {
        return false;
    }
    octets.iter().all(|part| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && (*part == "0" || !part.starts_with('0'))
            && part.parse::<u8>().is_ok()
    })
}

/// Removes backslashes, `@import`, and resource-loading CSS functions from shared CSS.
pub fn sanitize_shared_css(css: &str) -> String {
    let stripped: String = css.chars().filter(|&c| c != '\\').collect();

    // Pass 2: replace /@import\b[^;{]*;?/gi with a single space.
    let bytes = stripped.as_bytes();
    let mut after_import = String::with_capacity(stripped.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].len() >= 7
            && bytes[i..i + 7].eq_ignore_ascii_case(b"@import")
            && (i + 7 == bytes.len() || !is_ascii_word(bytes[i + 7]))
        {
            i += 7;
            while i < bytes.len() && bytes[i] != b';' && bytes[i] != b'{' {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b';' {
                i += 1;
            }
            after_import.push(' ');
            continue;
        }
        let ch = stripped[i..].chars().next().unwrap();
        after_import.push(ch);
        i += ch.len_utf8();
    }

    // Pass 3: replace /\b(?:image-set|image|url|src)\s*\([^)]*\)?/gi with "none".
    let bytes = after_import.as_bytes();
    let mut out = String::with_capacity(after_import.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_is_word = i > 0 && is_ascii_word(bytes[i - 1]);
        let mut matched_len = None;
        if !prev_is_word {
            for kw in ["image-set", "image", "url", "src"] {
                let len = kw.len();
                if bytes.len() - i >= len && bytes[i..i + len].eq_ignore_ascii_case(kw.as_bytes()) {
                    let mut j = i + len;
                    while j < after_import.len() {
                        let ch = after_import[j..].chars().next().unwrap();
                        if ch.is_whitespace() {
                            j += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    if j < bytes.len() && bytes[j] == b'(' {
                        j += 1;
                        while j < bytes.len() && bytes[j] != b')' {
                            j += 1;
                        }
                        if j < bytes.len() && bytes[j] == b')' {
                            j += 1;
                        }
                        matched_len = Some(j - i);
                        break;
                    }
                }
            }
        }
        if let Some(len) = matched_len {
            out.push_str("none");
            i += len;
        } else {
            let ch = after_import[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Checks whether a CSS selector can precede a rule block without injecting rules.
pub fn is_safe_selector(selector: &str) -> bool {
    if selector.trim().is_empty() {
        return false;
    }
    let chars: Vec<char> = selector.chars().collect();
    let mut closers: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let quote = closers.last().copied().filter(|&c| c == '"' || c == '\'');
        if matches!(ch, '\n' | '\r' | '\x0c' | '\0') {
            return false;
        }
        if ch == '\\' {
            i += 1;
            if i >= chars.len() || matches!(chars[i], '\n' | '\r' | '\x0c') {
                return false;
            }
        } else if let Some(q) = quote {
            if ch == q {
                closers.pop();
            }
        } else if ch == '"' || ch == '\'' {
            closers.push(ch);
        } else if ch == '(' {
            closers.push(')');
        } else if ch == '[' {
            closers.push(']');
        } else if ch == ')' || ch == ']' {
            if closers.pop() != Some(ch) {
                return false;
            }
        } else if matches!(ch, '{' | '}' | ';' | '@')
            || (ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*')
        {
            return false;
        }
        i += 1;
    }
    closers.is_empty()
}

fn is_windows_reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).to_ascii_lowercase();
    if matches!(base.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    if let Some(rest) = base
        .strip_prefix("com")
        .or_else(|| base.strip_prefix("lpt"))
    {
        return rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit();
    }
    false
}

/// Sanitizes a Boost name for use as an exported JSON filename.
pub fn sanitize_export_filename(name: &str) -> String {
    let filtered: String = name
        .chars()
        .filter(|&c| {
            !matches!(c, '/' | '?' | '<' | '>' | '\\' | ':' | '*' | '|' | '"')
                && !('\u{00}'..='\u{1f}').contains(&c)
                && !('\u{80}'..='\u{9f}').contains(&c)
        })
        .collect();
    if filtered.is_empty()
        || filtered.chars().all(|c| c == '.')
        || is_windows_reserved_name(&filtered)
    {
        return "New Boost".to_owned();
    }
    filtered
}

/// Returns the default `boostData` structure matching `ZenBoostsManager.getEmptyBoostEntry`.
pub fn empty_boost_data() -> Value {
    json!({
        "boostName": "My Boost",
        "dotAngleDeg": 131.61,
        "dotPos": { "x": 0.76, "y": 0.66 },
        "dotDistance": 0.91,
        "secondaryDotAngleDegDelta": 55,
        "secondaryDotPos": { "x": 0.5, "y": 0.81 },
        "brightness": 0.5,
        "saturation": 0.5,
        "contrast": 0.75,
        "fontFamily": "",
        "enableColorBoost": false,
        "smartInvert": false,
        "autoTheme": false,
        "textCaseOverride": "none",
        "sizeOverride": 1,
        "zapSelectors": [],
        "focusSelectors": [],
        "customCSS": "",
        "customJS": "",
        "changeWasMade": false
    })
}

fn json_same_shape(value: &Value, template: &Value) -> bool {
    matches!(
        (value, template),
        (Value::Null, Value::Null)
            | (Value::Bool(_), Value::Bool(_))
            | (Value::Number(_), Value::Number(_))
            | (Value::String(_), Value::String(_))
            | (Value::Array(_), Value::Array(_))
            | (Value::Object(_), Value::Object(_))
    )
}

/// Sanitizes shared or imported boost data into a safe local `boostData` object.
pub fn boost_data_from_shared(data: &Value, name: Option<&str>) -> Value {
    let mut result = empty_boost_data();
    let result_obj = result.as_object_mut().expect("empty_boost_data is object");
    let data_obj = data.as_object();

    let keys: Vec<String> = result_obj.keys().cloned().collect();
    for key in keys {
        let template = result_obj[&key].clone();
        let Some(raw) = data_obj.and_then(|obj| obj.get(&key)) else {
            continue;
        };
        let coerced = if template.is_number()
            && let Some(s) = raw.as_str()
            && !s.trim().is_empty()
        {
            s.trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or(Value::Null)
        } else {
            raw.clone()
        };
        if !json_same_shape(&coerced, &template) {
            continue;
        }
        match (&coerced, &template) {
            (Value::Array(items), Value::Array(_)) => {
                let strings: Vec<Value> = items
                    .iter()
                    .filter(|item| item.is_string())
                    .cloned()
                    .collect();
                result_obj.insert(key, Value::Array(strings));
            }
            (Value::Object(src), Value::Object(tmpl)) => {
                let mut merged = tmpl.clone();
                for (field, field_val) in src {
                    if let Some(tmpl_val) = tmpl.get(field)
                        && json_same_shape(field_val, tmpl_val)
                    {
                        merged.insert(field.clone(), field_val.clone());
                    }
                }
                result_obj.insert(key, Value::Object(merged));
            }
            (Value::Number(n), Value::Number(_)) => {
                if n.as_f64().is_some_and(f64::is_finite) {
                    result_obj.insert(key, coerced);
                } else {
                    result_obj.insert(key, template);
                }
            }
            _ => {
                result_obj.insert(key, coerced);
            }
        }
    }

    let css = result_obj
        .get("customCSS")
        .and_then(Value::as_str)
        .unwrap_or("");
    result_obj.insert(
        "customCSS".to_owned(),
        Value::String(sanitize_shared_css(css)),
    );
    result_obj.insert("customJS".to_owned(), Value::String(String::new()));

    for key in ["zapSelectors", "focusSelectors"] {
        let kept: Vec<Value> = result_obj
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter(|item| item.as_str().is_some_and(is_safe_selector))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        result_obj.insert(key.to_owned(), Value::Array(kept));
    }

    let font_ok = result_obj
        .get("fontFamily")
        .and_then(Value::as_str)
        .is_some_and(|s| s.chars().all(is_js_space_or_word));
    if !font_ok {
        result_obj.insert("fontFamily".to_owned(), Value::String(String::new()));
    }

    let text_case_ok = result_obj
        .get("textCaseOverride")
        .and_then(Value::as_str)
        .is_some_and(|s| matches!(s, "none" | "uppercase" | "lowercase" | "capitalize"));
    if !text_case_ok {
        result_obj.insert(
            "textCaseOverride".to_owned(),
            Value::String("none".to_owned()),
        );
    }

    if let Some(override_name) = name.filter(|s| !s.is_empty()) {
        result_obj.insert(
            "boostName".to_owned(),
            Value::String(override_name.to_owned()),
        );
    }
    result_obj.insert("changeWasMade".to_owned(), Value::Bool(true));
    result
}
