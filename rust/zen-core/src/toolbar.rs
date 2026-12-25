// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure browser-toolbar and portrait-capture helpers from
//! `src/zen/browser-toolbar/ZenBrowserToolbar.sys.mjs` and
//! `src/zen/browser-toolbar/ZenPortraitCapture.sys.mjs`.

use serde::{Deserialize, Serialize};

const HORIZONTAL_PADDING_RATIO: f64 = 0.1;
const VERTICAL_PADDING_RATIO: f64 = 0.12;

fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn is_local_development_uri(scheme: Option<&str>, ascii_host: Option<&str>) -> bool {
    let is_http =
        scheme.is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    is_http && matches!(ascii_host, Some("localhost" | "127.0.0.1" | "::1"))
}

/// Computes relative luminance using the exact `0.03928` threshold from `ZenBrowserToolbar.sys.mjs`.
pub fn relative_luminance(rgb: [f64; 3]) -> f64 {
    let linear = |channel: f64| {
        let value = channel / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

/// Packs `[r, g, b]` into Gecko's opaque ABGR `nscolor`, matching JS `ToInt32` bit packing.
pub fn pack_toolbar_color(rgb: [f64; 3]) -> u32 {
    let to_i32 = |v: f64| {
        if v.is_finite() {
            v.trunc() as i64 as i32 as u32
        } else {
            0
        }
    };
    0xff00_0000 | (to_i32(rgb[2]) << 16) | (to_i32(rgb[1]) << 8) | to_i32(rgb[0])
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolbarColorResult {
    pub css: String,
    pub color_scheme: String,
}

pub fn format_boosted_color(boosted: u32) -> ToolbarColorResult {
    let r = (boosted & 0xff) as u8;
    let g = ((boosted >> 8) & 0xff) as u8;
    let b = ((boosted >> 16) & 0xff) as u8;
    let color_scheme = if relative_luminance([r as f64, g as f64, b as f64]) > 0.179 {
        "light"
    } else {
        "dark"
    };
    ToolbarColorResult {
        css: format!("rgb({r},{g},{b})"),
        color_scheme: color_scheme.to_owned(),
    }
}

/// Splits a trimmed display URL into `[subdomainOrPrefix, domain, path]`.
pub fn address_parts(
    scheme: Option<&str>,
    display_host: Option<&str>,
    base_domain: Option<&str>,
    spec: &str,
    full_url: bool,
) -> [String; 3] {
    let trimmed = spec.strip_suffix('/').unwrap_or(spec);
    if !matches!(scheme, Some("http" | "https")) {
        return [String::new(), String::new(), trimmed.to_owned()];
    }
    let host = display_host.unwrap_or("");
    let labels: Vec<&str> = host.split('.').collect();
    let domain_labels = base_domain.map_or(labels.len(), |bd| bd.split('.').count());
    let start = labels.len().saturating_sub(domain_labels);
    let domain = labels[start..].join(".");
    let subdomain = host.strip_suffix(&domain).unwrap_or("");
    let Some(host_start) = trimmed.find(host) else {
        let short_sub = subdomain.strip_prefix("www.").unwrap_or(subdomain);
        return [short_sub.to_owned(), domain, String::new()];
    };
    if !full_url {
        let short_sub = subdomain.strip_prefix("www.").unwrap_or(subdomain);
        return [short_sub.to_owned(), domain, String::new()];
    }
    [
        format!("{}{}", &trimmed[..host_start], subdomain),
        domain,
        trimmed[host_start + host.len()..].to_owned(),
    ]
}

pub fn developer_host_sublabel(host_port: Option<&str>, host: Option<&str>) -> String {
    let raw = host_port.filter(|s| !s.is_empty()).or(host).unwrap_or("");
    raw.strip_prefix("www.").unwrap_or(raw).to_owned()
}

pub fn portrait_detect_mime(header: &[u8]) -> &'static str {
    const SIGNATURES: &[(&[u8], &str)] = &[
        (&[0x89, 0x50, 0x4e, 0x47], "image/png"),
        (&[0x47, 0x49, 0x46], "image/gif"),
        (&[0x42, 0x4d], "image/bmp"),
        (&[0x52, 0x49, 0x46, 0x46], "image/webp"),
    ];
    SIGNATURES
        .iter()
        .find(|(sig, _)| header.starts_with(sig))
        .map_or("image/jpeg", |(_, mime)| mime)
}

pub fn portrait_ease(progress: f64, ease_out: bool) -> f64 {
    if ease_out {
        1.0 - (1.0 - progress).powi(2)
    } else if progress < 0.5 {
        2.0 * progress * progress
    } else {
        1.0 - (2.0 - 2.0 * progress).powi(2) / 2.0
    }
}

pub fn portrait_lerp_hue(from: f64, to: f64, progress: f64) -> f64 {
    let delta = ((to - from + 540.0) % 360.0) - 180.0;
    from + delta * progress
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitGradientColors {
    pub top_left: String,
    pub top_right: String,
    pub bottom_left: String,
    pub bottom_right: String,
}

fn oklch(lightness: u8, chroma: f64, hue: f64) -> String {
    format!("oklch({lightness}% {chroma} {hue} / 1)")
}

pub fn portrait_gradient_colors(hue: f64) -> PortraitGradientColors {
    PortraitGradientColors {
        top_left: oklch(80, 0.14, hue - 30.0),
        top_right: oklch(86, 0.12, hue + 45.0),
        bottom_left: oklch(88, 0.1, hue - 5.0),
        bottom_right: oklch(91, 0.08, hue + 20.0),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitLayout {
    pub width: f64,
    pub height: f64,
    pub card_x: f64,
    pub card_y: f64,
    pub card_width: f64,
    pub card_height: f64,
}

pub fn portrait_layout(
    desktop_w: Option<f64>,
    desktop_h: Option<f64>,
    screen_w: f64,
    screen_h: f64,
    dpr: f64,
    snapshot_w: f64,
    snapshot_h: f64,
) -> PortraitLayout {
    let width = desktop_w.unwrap_or(screen_w * dpr);
    let height = desktop_h.unwrap_or(screen_h * dpr);
    let fit = ((width * (1.0 - 2.0 * HORIZONTAL_PADDING_RATIO)) / snapshot_w)
        .min((height * (1.0 - 2.0 * VERTICAL_PADDING_RATIO)) / snapshot_h);
    let card_width = js_round(snapshot_w * fit);
    let card_height = js_round(snapshot_h * fit);
    PortraitLayout {
        width,
        height,
        card_x: js_round((width - card_width) / 2.0),
        card_y: js_round((height - card_height) / 2.0),
        card_width,
        card_height,
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn portrait_cover_rect(target_w: f64, target_h: f64, image_w: f64, image_h: f64) -> CoverRect {
    let cover = (target_w / image_w).max(target_h / image_h);
    let width = image_w * cover;
    let height = image_h * cover;
    CoverRect {
        x: (target_w - width) / 2.0,
        y: (target_h - height) / 2.0,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_uri_color_and_address_helpers() {
        assert!(is_local_development_uri(Some("http"), Some("localhost")));
        assert!(is_local_development_uri(Some("https"), Some("127.0.0.1")));
        assert!(is_local_development_uri(Some("HTTP"), Some("::1")));
        assert!(!is_local_development_uri(Some("ftp"), Some("localhost")));
        assert!(!is_local_development_uri(
            Some("https"),
            Some("localhost.example.com")
        ));
        assert!(!is_local_development_uri(Some("about"), None));

        assert_eq!(relative_luminance([0.0, 0.0, 0.0]), 0.0);
        assert!((relative_luminance([255.0, 255.0, 255.0]) - 1.0).abs() < 1e-12);

        let packed = pack_toolbar_color([20.0, 40.0, 160.0]);
        assert_eq!(packed, 0xffa0_2814);
        assert_eq!(
            format_boosted_color(packed),
            ToolbarColorResult {
                css: "rgb(20,40,160)".to_owned(),
                color_scheme: "dark".to_owned(),
            }
        );
        assert_eq!(
            format_boosted_color(pack_toolbar_color([255.0, 255.0, 255.0])).color_scheme,
            "light"
        );

        assert_eq!(
            address_parts(
                Some("https"),
                Some("www.example.com"),
                Some("example.com"),
                "www.example.com/foo/",
                false
            ),
            ["", "example.com", ""]
        );
        assert_eq!(
            address_parts(
                Some("https"),
                Some("sub.example.com"),
                Some("example.com"),
                "sub.example.com/foo/",
                false
            ),
            ["sub.", "example.com", ""]
        );
        assert_eq!(
            address_parts(
                Some("https"),
                Some("sub.example.com"),
                Some("example.com"),
                "https://sub.example.com/foo/bar/",
                true
            ),
            ["https://sub.", "example.com", "/foo/bar"]
        );
        assert_eq!(
            address_parts(Some("about"), None, None, "about:settings/", true),
            ["", "", "about:settings"]
        );
        assert_eq!(
            developer_host_sublabel(Some("www.localhost:3000"), Some("localhost")),
            "localhost:3000"
        );
        assert_eq!(
            developer_host_sublabel(Some(""), Some("www.example.com")),
            "example.com"
        );
    }

    #[test]
    fn portrait_mime_easing_hue_gradient_layout_and_cover() {
        assert_eq!(portrait_detect_mime(&[0x89, 0x50, 0x4e, 0x47]), "image/png");
        assert_eq!(portrait_detect_mime(&[0x47, 0x49, 0x46, 0x38]), "image/gif");
        assert_eq!(portrait_detect_mime(&[0x42, 0x4d, 0x00]), "image/bmp");
        assert_eq!(
            portrait_detect_mime(&[0x52, 0x49, 0x46, 0x46]),
            "image/webp"
        );
        assert_eq!(portrait_detect_mime(&[0xff, 0xd8, 0xff]), "image/jpeg");

        assert_eq!(portrait_ease(0.25, false), 0.125);
        assert_eq!(portrait_ease(0.75, false), 0.875);
        assert_eq!(portrait_ease(0.5, true), 0.75);

        assert_eq!(portrait_lerp_hue(350.0, 10.0, 0.5), 360.0);
        assert_eq!(portrait_lerp_hue(10.0, 350.0, 0.5), 0.0);

        let colors = portrait_gradient_colors(48.0);
        assert_eq!(colors.top_left, "oklch(80% 0.14 18 / 1)");
        assert_eq!(colors.top_right, "oklch(86% 0.12 93 / 1)");
        assert_eq!(colors.bottom_left, "oklch(88% 0.1 43 / 1)");
        assert_eq!(colors.bottom_right, "oklch(91% 0.08 68 / 1)");

        let layout = portrait_layout(None, None, 1000.0, 500.0, 2.0, 1600.0, 1000.0);
        assert_eq!(layout.width, 2000.0);
        assert_eq!(layout.height, 1000.0);
        assert_eq!(layout.card_width, 1216.0);
        assert_eq!(layout.card_height, 760.0);
        assert_eq!(layout.card_x, 392.0);
        assert_eq!(layout.card_y, 120.0);

        let cover = portrait_cover_rect(64.0, 64.0, 200.0, 100.0);
        assert_eq!(cover.width, 128.0);
        assert_eq!(cover.height, 64.0);
        assert_eq!(cover.x, -32.0);
        assert_eq!(cover.y, 0.0);
    }
}
