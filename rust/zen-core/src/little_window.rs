// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Zen Little Window sizing, placement, and window-feature helpers mirroring
//! `src/zen/little-window/ZenLittleWindow.sys.mjs`.

use serde::{Deserialize, Serialize};

pub const LITTLE_WINDOW_WIDTH: f64 = 1200.0;
pub const LITTLE_WINDOW_HEIGHT: f64 = 800.0;
pub const LITTLE_WINDOW_BAR_WIDTH: f64 = 680.0;
pub const LITTLE_WINDOW_BAR_HEIGHT: f64 = 66.0;
pub const LITTLE_WINDOW_MIN_WIDTH: f64 = 400.0;
pub const LITTLE_WINDOW_MIN_HEIGHT: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LittleWindowSize {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LittleWindowPosition {
    pub left: i64,
    pub top: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LittleWindowPositionInput {
    pub width: f64,
    pub height: f64,
    pub pointer_x: f64,
    pub pointer_y: f64,
    pub avail_left: f64,
    pub avail_top: f64,
    pub avail_width: f64,
    pub avail_height: f64,
    pub screen_scale: f64,
    pub features_scale: f64,
    pub at_pointer: bool,
}

/// Mirrors JavaScript `parseInt(raw, 10)` for finite integer preference strings.
fn js_parse_int_10(raw: Option<&str>) -> Option<f64> {
    let s = raw?.trim_start();
    let (neg, rest) = if let Some(after) = s.strip_prefix('-') {
        (true, after)
    } else if let Some(after) = s.strip_prefix('+') {
        (false, after)
    } else {
        (false, s)
    };
    let end = rest
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    let value = rest[..end].parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(if neg { -value } else { value })
}

/// Mirrors JS `Math.max(min, Math.min(value, max))` (note: when `min > max`, `min` wins).
fn js_clamp(value: f64, min: f64, max: f64) -> f64 {
    min.max(value.min(max))
}

/// Mirrors JS `Math.round(x)` (half toward +∞, e.g. `-0.5` rounds to `0`).
fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// Resolves stored little-window dimensions, enforcing minimums and optional screen bounds.
pub fn little_window_size(
    stored_width: Option<&str>,
    stored_height: Option<&str>,
    avail_width: Option<f64>,
    avail_height: Option<f64>,
) -> LittleWindowSize {
    let width = js_parse_int_10(stored_width)
        .map_or(LITTLE_WINDOW_WIDTH, |v| v.max(LITTLE_WINDOW_MIN_WIDTH));
    let height = js_parse_int_10(stored_height)
        .map_or(LITTLE_WINDOW_HEIGHT, |v| v.max(LITTLE_WINDOW_MIN_HEIGHT));
    LittleWindowSize {
        width: avail_width.map_or(width, |max_w| width.min(max_w)),
        height: avail_height.map_or(height, |max_h| height.min(max_h)),
    }
}

/// Computes the clamped little-window top-left coordinates in opener/primary CSS pixels.
pub fn little_window_position(input: &LittleWindowPositionInput) -> LittleWindowPosition {
    let desktop_width = input.width * input.screen_scale;
    let desktop_height = input.height * input.screen_scale;
    let center_x = if input.at_pointer {
        input.pointer_x
    } else {
        input.avail_left + input.avail_width / 2.0
    };
    let center_y = if input.at_pointer {
        input.pointer_y
    } else {
        input.avail_top + input.avail_height / 2.0
    };
    let left = js_clamp(
        center_x - desktop_width / 2.0,
        input.avail_left,
        input.avail_left + input.avail_width - desktop_width,
    );
    let top = js_clamp(
        center_y - desktop_height / 2.0,
        input.avail_top,
        input.avail_top + input.avail_height - desktop_height,
    );
    LittleWindowPosition {
        left: js_round(left / input.features_scale),
        top: js_round(top / input.features_scale),
    }
}

/// Builds the `BrowserWindowTracker.openWindow` features string for a little window.
pub fn little_window_features(
    width: f64,
    height: f64,
    position: Option<&LittleWindowPosition>,
) -> String {
    match position {
        Some(pos) => format!(
            "width={width},height={height},left={},top={}",
            pos.left, pos.top
        ),
        None => format!("width={width},height={height},centerscreen"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_parses_int_applies_min_and_screen_cap() {
        assert_eq!(
            little_window_size(None, None, None, None),
            LittleWindowSize {
                width: 1200.0,
                height: 800.0,
            }
        );
        assert_eq!(
            little_window_size(Some("850px"), Some("  300"), None, None),
            LittleWindowSize {
                width: 850.0,
                height: 300.0,
            }
        );
        assert_eq!(
            little_window_size(Some(""), Some("abc"), Some(1000.0), Some(700.0)),
            LittleWindowSize {
                width: 1000.0,
                height: 700.0,
            }
        );
        assert_eq!(
            little_window_size(Some("100"), Some("50"), None, None),
            LittleWindowSize {
                width: 400.0,
                height: 300.0,
            }
        );
    }

    #[test]
    fn position_handles_pointer_center_hidpi_and_clamping() {
        // Centered on screen with 2x screen scale and 1x opener features scale.
        let pos = little_window_position(&LittleWindowPositionInput {
            width: 600.0,
            height: 400.0,
            pointer_x: 100.0,
            pointer_y: 100.0,
            avail_left: 0.0,
            avail_top: 50.0,
            avail_width: 2000.0,
            avail_height: 1200.0,
            screen_scale: 2.0,
            features_scale: 1.0,
            at_pointer: false,
        });
        assert_eq!(
            pos,
            LittleWindowPosition {
                left: 400,
                top: 250
            }
        );

        // Clamped to top-left when pointer is near origin.
        let clamped_min = little_window_position(&LittleWindowPositionInput {
            width: 600.0,
            height: 400.0,
            pointer_x: 10.0,
            pointer_y: 20.0,
            avail_left: 100.0,
            avail_top: 80.0,
            avail_width: 1920.0,
            avail_height: 1080.0,
            screen_scale: 1.0,
            features_scale: 2.0,
            at_pointer: true,
        });
        assert_eq!(clamped_min, LittleWindowPosition { left: 50, top: 40 });

        // Oversized window pins to avail_left / avail_top just like JS Math.max(min, Math.min(val, max)).
        let oversized = little_window_position(&LittleWindowPositionInput {
            width: 1500.0,
            height: 1000.0,
            pointer_x: 900.0,
            pointer_y: 600.0,
            avail_left: 20.0,
            avail_top: 30.0,
            avail_width: 1000.0,
            avail_height: 700.0,
            screen_scale: 1.0,
            features_scale: 1.0,
            at_pointer: true,
        });
        assert_eq!(oversized, LittleWindowPosition { left: 20, top: 30 });

        assert_eq!(
            little_window_features(680.0, 66.0, None),
            "width=680,height=66,centerscreen"
        );
        assert_eq!(
            little_window_features(
                1200.0,
                800.0,
                Some(&LittleWindowPosition { left: 10, top: 20 })
            ),
            "width=1200,height=800,left=10,top=20"
        );
    }
}
