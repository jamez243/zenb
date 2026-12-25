// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure spring physics, arc animation keyframes, popup placement, XUL text
//! escaping, and swipe gesture kinematics shared by Zen's UI controllers.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

const SPRING_SETTLE_DISTANCE: f64 = 0.01;
const MAX_SPRING_SAMPLES: usize = 60_000;

const GLANCE_ARC_STEPS: usize = 90;
const GLANCE_MAX_ARC_HEIGHT: f64 = 30.0;
const GLANCE_ARC_HEIGHT_RATIO: f64 = 0.4;
const GLANCE_WIDTH_PERCENT: f64 = 0.8;
const GLANCE_AVAILABLE_SPACE_FACTOR: f64 = 0.6;

const DOWNLOAD_ARC_STEPS: usize = 60;
const DOWNLOAD_MAX_ARC_HEIGHT: f64 = 1200.0;
const DOWNLOAD_ARC_HEIGHT_RATIO: f64 = 2.0;
const DOWNLOAD_SCALE_END: f64 = 0.45;
const DOWNLOAD_AVAILABLE_SPACE_FACTOR: f64 = 0.8;

const ADD_SWIPE_SUCCESS_THRESHOLD: f64 = 0.8;
const ADD_SWIPE_DAMPING_DIMENSION: f64 = 0.2;
const ADD_SWIPE_RUBBER_BAND_CONSTANT: f64 = 0.08;
const ADD_SWIPE_ENTRY_PROGRESS: f64 = 0.75;
const ADD_SWIPE_ENTRY_TRAVEL: f64 = 55.0;
const ADD_SWIPE_SPACES_TRANSLATION: f64 = -25.0;

fn norm_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpringProgress {
    pub progress: Vec<f64>,
    pub duration: f64,
}

/// Samples a unit spring released from rest (`ZenUIManager.springProgress`).
pub fn spring_progress(duration_ms: f64, bounce: f64) -> SpringProgress {
    if !duration_ms.is_finite() || duration_ms <= 0.0 {
        return SpringProgress {
            progress: vec![0.0, 1.0],
            duration: 0.0,
        };
    }
    let bounce = if bounce.is_finite() { bounce } else { 0.0 };
    let damping_ratio = (1.0 - bounce).clamp(0.05, 1.0);
    let settled = SPRING_SETTLE_DISTANCE;
    let omega = (2.0 * PI) / ((duration_ms / 1000.0) * 1.2);
    let seconds = if damping_ratio < 1.0 {
        -((settled * (1.0 - damping_ratio * damping_ratio).sqrt()) / damping_ratio).ln()
            / (damping_ratio * omega)
    } else {
        let mut low = 0.0_f64;
        let mut high = 100.0_f64;
        for _ in 0..60 {
            let mid = (low + high) / 2.0;
            if (-mid).exp() * (1.0 + mid) > settled {
                low = mid;
            } else {
                high = mid;
            }
        }
        (low + high) / 2.0 / omega
    };
    let samples = ((seconds * 120.0).ceil().max(12.0) as usize).min(MAX_SPRING_SAMPLES);
    let mut progress = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let t = (i as f64 / samples as f64) * seconds;
        let decay = (-damping_ratio * omega * t).exp();
        let value = if damping_ratio < 1.0 {
            let omega_d = omega * (1.0 - damping_ratio * damping_ratio).sqrt();
            1.0 - decay
                * ((omega_d * t).cos() + ((damping_ratio * omega) / omega_d) * (omega_d * t).sin())
        } else {
            1.0 - decay * (1.0 + omega * t)
        };
        progress.push(value);
    }
    progress[samples] = 1.0;
    SpringProgress {
        progress,
        duration: seconds * 1000.0,
    }
}

/// Visual duration needed so a spring fully settles after `duration_ms`
/// (`ZenUIManager.springVisualDuration`).
pub fn spring_visual_duration(duration_ms: f64, bounce: f64) -> f64 {
    let settle_ratio = spring_progress(1000.0, bounce).duration / 1000.0;
    if !settle_ratio.is_finite() || settle_ratio == 0.0 {
        return 0.0;
    }
    duration_ms / settle_ratio
}

/// Replays a spring so overshoot settles more slowly and gently
/// (`ZenGlanceManager.#softenSettle`).
pub fn soften_settle(progress: &[f64]) -> Vec<f64> {
    const SETTLE_STRETCH: f64 = 2.2;
    const SETTLE_OVERSHOOT: f64 = 0.5;
    const SETTLE_BLEND: f64 = 0.35;

    if progress.len() < 2 {
        return progress.to_vec();
    }
    let last = progress.len() - 1;
    let Some(arrival) = progress.iter().position(|&value| value >= 1.0) else {
        return progress.to_vec();
    };
    if arrival == 0 || arrival >= last {
        return progress.to_vec();
    }
    let blend = (arrival as f64 * SETTLE_BLEND).max(1.0);
    let settling = |position: f64| -> f64 {
        let t = ((position - (arrival as f64 - blend)) / (2.0 * blend)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let last_f = last as f64;
    let mut positions = vec![0.0_f64];
    while let Some(&position) = positions.last() {
        if position >= last_f {
            break;
        }
        let rate = 1.0 + (1.0 / SETTLE_STRETCH - 1.0) * settling(position);
        positions.push((position + rate).min(last_f));
    }
    let sample_at = |values: &[f64], index: f64| -> f64 {
        let low = index.floor().max(0.0) as usize;
        let high = (values.len() - 1).min(low + 1);
        let low = low.min(values.len() - 1);
        values[low] + (values[high] - values[low]) * (index - low as f64)
    };
    let mut softened = Vec::with_capacity(progress.len());
    for i in 0..=last {
        let position = sample_at(
            &positions,
            (i as f64 / last_f) * (positions.len() - 1) as f64,
        );
        let value = sample_at(progress, position);
        let overshoot = 1.0 + (SETTLE_OVERSHOOT - 1.0) * settling(position);
        softened.push(if value > 1.0 {
            1.0 + (value - 1.0) * overshoot
        } else {
            value
        });
    }
    softened[last] = 1.0;
    softened
}

/// Computes the softened opening spring for Glance (`ZenGlanceManager.#openingSpring`).
pub fn opening_spring(duration_ms: f64, bounce: f64) -> SpringProgress {
    let visual = spring_visual_duration(duration_ms, bounce);
    let spring = spring_progress(visual, bounce);
    SpringProgress {
        progress: soften_settle(&spring.progress),
        duration: spring.duration,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceArcInput {
    pub client_x: f64,
    pub client_y: f64,
    pub width: f64,
    pub height: f64,
    pub ref_width: f64,
    pub ref_height: f64,
    pub viewport_height: f64,
    pub direction: String,
    pub opening_duration_ms: f64,
    pub bounce: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceArcSequence {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub scale_x: Vec<f64>,
    pub scale_y: Vec<f64>,
}

/// Computes Glance opening or closing arc keyframes (`ZenGlanceManager.#createGlanceArcSequence`).
pub fn glance_arc_sequence(input: &GlanceArcInput) -> GlanceArcSequence {
    let target_ref_width = input.ref_width * GLANCE_WIDTH_PERCENT;
    let target_ref_height = input.ref_height;

    let (start_x, start_y, start_w, start_h, end_x, end_y, end_w, end_h) =
        if input.direction == "opening" {
            (
                input.client_x + input.width / 2.0,
                input.client_y + input.height / 2.0,
                input.width,
                input.height,
                input.ref_width / 2.0,
                input.ref_height / 2.0,
                target_ref_width,
                target_ref_height,
            )
        } else {
            (
                input.ref_width / 2.0,
                input.ref_height / 2.0,
                target_ref_width,
                target_ref_height,
                (input.client_x + input.width / 2.0).floor(),
                (input.client_y + input.height / 2.0).floor(),
                input.width,
                input.height,
            )
        };

    let dx_total = end_x - start_x;
    let dy_total = end_y - start_y;
    let distance = (dx_total * dx_total + dy_total * dy_total).sqrt();

    let available_top = start_y.min(end_y);
    let available_bottom = input.viewport_height - start_y.max(end_y);
    let should_arc_downward = available_bottom > available_top;
    let available_space = if should_arc_downward {
        available_bottom
    } else {
        available_top
    };
    let arc_height = (distance * GLANCE_ARC_HEIGHT_RATIO)
        .min(GLANCE_MAX_ARC_HEIGHT)
        .min(available_space * GLANCE_AVAILABLE_SPACE_FACTOR);
    let arc_direction = if should_arc_downward { 1.0 } else { -1.0 };

    let spring = opening_spring(input.opening_duration_ms, input.bounce).progress;
    let is_opening = input.direction == "opening";
    let steps = GLANCE_ARC_STEPS;

    let mut x_vals = Vec::with_capacity(steps + 1);
    let mut y_vals = Vec::with_capacity(steps + 1);
    let mut scale_x_vals = Vec::with_capacity(steps + 1);
    let mut scale_y_vals = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let progress = i as f64 / steps as f64;
        let eased = if is_opening {
            let idx = (progress * (spring.len().saturating_sub(1)) as f64).round() as usize;
            spring[idx.min(spring.len().saturating_sub(1))]
        } else {
            1.0 - (1.0 - progress).powi(6)
        };
        let current_width = start_w + (end_w - start_w) * eased;
        let current_height = start_h + (end_h - start_h) * eased;
        let scale_x = if target_ref_width != 0.0 {
            current_width / target_ref_width
        } else {
            0.0
        };
        let scale_y = if target_ref_height != 0.0 {
            current_height / target_ref_height
        } else {
            0.0
        };

        let x = start_x + dx_total * eased;
        let y = start_y
            + dy_total * eased
            + arc_direction * arc_height * (1.0 - (2.0 * eased - 1.0).powi(2));

        x_vals.push(norm_zero(x - current_width / 2.0));
        y_vals.push(norm_zero(y - current_height / 2.0));
        scale_x_vals.push(norm_zero(scale_x));
        scale_y_vals.push(norm_zero(scale_y));
    }

    GlanceArcSequence {
        x: x_vals,
        y: y_vals,
        scale_x: scale_x_vals,
        scale_y: scale_y_vals,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadArcInput {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub viewport_height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadArcSequence {
    pub offset: Vec<f64>,
    pub opacity: Vec<f64>,
    pub transform: Vec<String>,
}

fn ease_in_out_quad(t: f64) -> f64 {
    if t < 0.5 {
        2.0 * t * t
    } else {
        -1.0 + (4.0 - 2.0 * t) * t
    }
}

/// Computes download arc keyframes (`ZenDownloadAnimation.#calculateDistance`,
/// `#calculateOptimalArc`, and `#createArcAnimationSequence`).
pub fn download_arc_sequence(input: &DownloadArcInput) -> DownloadArcSequence {
    let distance_x = input.end_x - input.start_x;
    let distance_y = input.end_y - input.start_y;
    let distance = (distance_x * distance_x + distance_y * distance_y).sqrt();

    let available_top = input.start_y.min(input.end_y);
    let available_bottom = input.viewport_height - input.start_y.max(input.end_y);
    let should_arc_downward = available_bottom > available_top;
    let available_space = if should_arc_downward {
        available_bottom
    } else {
        available_top
    };
    let arc_height = (distance * DOWNLOAD_ARC_HEIGHT_RATIO)
        .min(DOWNLOAD_MAX_ARC_HEIGHT)
        .min(available_space * DOWNLOAD_AVAILABLE_SPACE_FACTOR);
    let arc_direction = if should_arc_downward { 1.0 } else { -1.0 };

    let steps = DOWNLOAD_ARC_STEPS;
    let mut offset = Vec::with_capacity(steps + 1);
    let mut opacity_vals = Vec::with_capacity(steps + 1);
    let mut transform = Vec::with_capacity(steps + 1);
    let mut previous_rotation = 0.0_f64;

    for i in 0..=steps {
        let progress = i as f64 / steps as f64;
        let eased = ease_in_out_quad(progress);

        let opacity = if progress < 0.3 {
            0.3 + (progress / 0.3) * 0.6
        } else if progress < 0.98 {
            0.9 + ((progress - 0.3) / 0.6) * 0.1
        } else {
            1.0 - ((progress - 0.9) / 0.1)
        };

        let scale = if progress < 0.5 {
            0.5 + (progress / 0.5) * 1.3
        } else {
            1.8 - ((progress - 0.5) / 0.5) * (1.8 - DOWNLOAD_SCALE_END)
        };

        let x = norm_zero(distance_x * eased);
        let y = norm_zero(
            distance_y * eased + arc_direction * arc_height * (1.0 - (2.0 * eased - 1.0).powi(2)),
        );

        let mut rotation = previous_rotation;
        if i > 0 {
            let prev_eased = ease_in_out_quad((i - 1) as f64 / steps as f64);
            let prev_x = distance_x * prev_eased;
            let prev_adjusted_progress = prev_eased * 2.0 - 1.0;
            // Intentionally matches upstream ZenDownloadAnimation.mjs line 336 (`* 2`, not `** 2`).
            let prev_vertical_offset =
                arc_direction * arc_height * (1.0 - prev_adjusted_progress * 2.0);
            let prev_y = distance_y * prev_eased + prev_vertical_offset;

            let target_rotation = (y - prev_y).atan2(x - prev_x) * (180.0 / PI);
            rotation += (target_rotation - previous_rotation) * 0.01;
            previous_rotation = rotation;
        }
        let rotation = norm_zero(rotation);
        let scale = norm_zero(scale);

        offset.push(norm_zero(progress));
        opacity_vals.push(norm_zero(opacity));
        transform.push(format!(
            "translate(calc({x}px - 50%), calc({y}px - 50%)) rotate({rotation}deg) scale({scale})"
        ));
    }

    DownloadArcSequence {
        offset,
        opacity: opacity_vals,
        transform,
    }
}

/// Checks whether a DOMRect lies visibly inside the viewport
/// (`ZenDownloadAnimation.#isElementVisible`).
pub fn is_rect_visible(
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
    viewport_width: f64,
    viewport_height: f64,
) -> bool {
    !(bottom < 1.0 || right < 1.0 || top > viewport_height || left > viewport_width)
}

/// Resolves download animation side (`ZenDownloadAnimation.#areTabsOnRightSide`).
pub fn download_tabs_on_right(popup_position: i32, vertical_right_side: bool) -> bool {
    match popup_position {
        1 => false,
        2 => true,
        _ => vertical_right_side,
    }
}

/// Picks the XUL popup anchor corner (`ZenUIManager.panelUIPosition`).
pub fn panel_ui_position(
    in_sidebar_top_buttons: bool,
    single_toolbar: bool,
    tabs_on_right: bool,
    panel_id: Option<&str>,
) -> &'static str {
    let align_right = if single_toolbar {
        tabs_on_right || panel_id == Some("unified-extensions-panel")
    } else {
        panel_id == Some("zen-unified-site-data-panel")
    };
    if align_right {
        return "bottomright topright";
    }
    if in_sidebar_top_buttons {
        "topleft topleft"
    } else {
        "bottomleft topleft"
    }
}

/// Escapes `&`, `<`, and `>` for XUL text (`ZenUIManager.createValidXULText`).
pub fn escape_xul_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwipeUpdateResult {
    pub translate_x: f64,
    pub next_last_delta: f64,
    pub direction_update: Option<&'static str>,
    pub clear_animated_backgrounds: bool,
}

/// Computes damped workspace strip translation during a swipe gesture
/// (`ZenSpacesSwipe.#handleSwipeUpdate`).
pub fn swipe_update(
    delta_raw: f64,
    delta_multiplier: f64,
    last_delta: f64,
    strip_width: f64,
) -> SwipeUpdateResult {
    let delta = delta_raw * delta_multiplier;
    let mut translate_x = last_delta + delta;
    let mut next_last_delta = last_delta;

    let denom = strip_width * 4.5;
    let force_multiplier = if denom.is_finite() && denom > 0.0 {
        (1.0 - translate_x.abs() / denom).min(1.0)
    } else {
        f64::NAN
    };
    if force_multiplier > 0.5 {
        translate_x *= force_multiplier;
        next_last_delta = delta + (translate_x - delta) * 0.5;
    } else {
        translate_x = last_delta;
    }

    let clear_animated_backgrounds = delta.abs() > 0.9;
    let direction_update = if clear_animated_backgrounds {
        Some(if delta > 0.0 { "left" } else { "right" })
    } else {
        None
    };

    SwipeUpdateResult {
        translate_x: norm_zero(translate_x),
        next_last_delta: norm_zero(next_last_delta),
        direction_update,
        clear_animated_backgrounds,
    }
}

/// Decides which edge action a swipe turns into (`ZenSpacesSwipe.#decideAction`).
pub fn swipe_decide_action(
    translate_x: f64,
    allowed_library: bool,
    allowed_add_space: bool,
    library_on_right: bool,
) -> Option<&'static str> {
    if translate_x == 0.0 || !translate_x.is_finite() {
        return None;
    }
    let towards_library = if library_on_right {
        translate_x < 0.0
    } else {
        translate_x > 0.0
    };
    if allowed_library && towards_library {
        Some("library")
    } else if allowed_add_space && !towards_library {
        Some("add-space")
    } else {
        None
    }
}

/// Resolves workspace swipe end step (`ZenSpacesSwipe.#handleSwipeEnd`).
pub fn swipe_direction(is_direction_right: bool, is_rtl: bool, natural_scroll: bool) -> i32 {
    let move_forward = is_direction_right != is_rtl;
    let raw = if move_forward { 1 } else { -1 };
    let direction = if natural_scroll { -1 } else { 1 };
    raw * direction
}

fn ease_in_out_sine(x: f64) -> f64 {
    let clamped = x.clamp(0.0, 1.0);
    -(((PI * clamped).cos() - 1.0) / 2.0)
}

fn rubber_band(offset: f64, dimension: f64, constant: f64) -> f64 {
    if offset == 0.0 || dimension == 0.0 {
        return 0.0;
    }
    let sign = if offset > 0.0 {
        1.0
    } else if offset < 0.0 {
        -1.0
    } else {
        0.0
    };
    dimension * (1.0 - (-(offset.abs() * constant) / dimension).exp()) * sign
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSwipeResult {
    pub progress: f64,
    pub entry_progress: f64,
    pub translate_x_pct: f64,
    pub stroke_dasharray_pct: f64,
    pub strip_translate_x: f64,
    pub toggled_ready: bool,
}

/// Computes visual properties for a direct add-space swipe progress value
/// (`ZenSpaceAddSwipe.#progress` setter).
pub fn add_swipe_visuals(value: f64, tabs_on_right: bool, prev_progress: f64) -> AddSwipeResult {
    let is_now_ready = prev_progress < 1.0 && value >= 1.0;
    let is_now_unready = prev_progress >= 1.0 && value < 1.0;
    let entry_progress = (value / ADD_SWIPE_ENTRY_PROGRESS).min(1.0);
    let right_side_factor = if tabs_on_right { -1.0 } else { 1.0 };

    AddSwipeResult {
        progress: norm_zero(value),
        entry_progress: norm_zero(entry_progress),
        translate_x_pct: norm_zero(
            (1.0 - entry_progress) * right_side_factor * ADD_SWIPE_ENTRY_TRAVEL,
        ),
        stroke_dasharray_pct: norm_zero(ease_in_out_sine(value) * 100.0),
        strip_translate_x: norm_zero(value * ADD_SWIPE_SPACES_TRANSLATION * right_side_factor),
        toggled_ready: is_now_ready || is_now_unready,
    }
}

/// Computes damped progress and visuals from a gesture delta
/// (`ZenSpaceAddSwipe.swipeProgress`).
pub fn add_swipe_progress(
    gesture_amount: f64,
    library_on_right: bool,
    tabs_on_right: bool,
    prev_progress: f64,
) -> AddSwipeResult {
    let translation = if !library_on_right {
        -gesture_amount
    } else {
        gesture_amount
    };
    let delta_progress = translation / ADD_SWIPE_SUCCESS_THRESHOLD;
    let damped = if delta_progress < 0.0 {
        rubber_band(
            delta_progress,
            ADD_SWIPE_DAMPING_DIMENSION,
            ADD_SWIPE_RUBBER_BAND_CONSTANT,
        )
    } else if delta_progress > 1.0 {
        1.0 + rubber_band(
            delta_progress - 1.0,
            ADD_SWIPE_DAMPING_DIMENSION,
            ADD_SWIPE_RUBBER_BAND_CONSTANT,
        )
    } else {
        delta_progress
    };
    add_swipe_visuals(damped, tabs_on_right, prev_progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_physics_and_soften_settle() {
        let under = spring_progress(350.0, 0.2);
        assert!(under.duration > 350.0);
        assert_eq!(*under.progress.last().unwrap(), 1.0);
        assert!(under.progress.iter().any(|&v| v > 1.0));

        let critical = spring_progress(350.0, 0.0);
        assert_eq!(*critical.progress.last().unwrap(), 1.0);
        assert!(critical.progress.iter().all(|&v| v <= 1.0 + 1e-12));

        let fallback = spring_progress(0.0, 0.2);
        assert_eq!(fallback.progress, vec![0.0, 1.0]);
        assert_eq!(fallback.duration, 0.0);

        let visual = spring_visual_duration(350.0, 0.2);
        let settled = spring_progress(visual, 0.2);
        assert!((settled.duration - 350.0).abs() < 1e-6);

        let soft = soften_settle(&under.progress);
        assert_eq!(soft.len(), under.progress.len());
        assert_eq!(*soft.last().unwrap(), 1.0);
        assert_eq!(soften_settle(&[0.0, 0.5]), vec![0.0, 0.5]);
    }

    #[test]
    fn glance_and_download_arc_sequences() {
        let open = glance_arc_sequence(&GlanceArcInput {
            client_x: 100.0,
            client_y: 80.0,
            width: 200.0,
            height: 40.0,
            ref_width: 1200.0,
            ref_height: 800.0,
            viewport_height: 900.0,
            direction: "opening".to_owned(),
            opening_duration_ms: 350.0,
            bounce: 0.2,
        });
        assert_eq!(open.x.len(), 91);
        assert!((open.x[0] - 100.0).abs() < 1e-6);
        assert!((open.x[90] - 120.0).abs() < 1e-6);
        assert!((open.scale_x[90] - 1.0).abs() < 1e-6);
        assert!((open.scale_y[90] - 1.0).abs() < 1e-6);

        let close = glance_arc_sequence(&GlanceArcInput {
            client_x: 100.5,
            client_y: 80.5,
            width: 200.0,
            height: 40.0,
            ref_width: 1200.0,
            ref_height: 800.0,
            viewport_height: 900.0,
            direction: "closing".to_owned(),
            opening_duration_ms: 350.0,
            bounce: 0.2,
        });
        assert_eq!(close.x.len(), 91);
        assert!((close.scale_x[0] - 1.0).abs() < 1e-6);
        assert!((close.x[90] - 100.0).abs() < 1e-6);

        let dl_down = download_arc_sequence(&DownloadArcInput {
            start_x: 200.0,
            start_y: 100.0,
            end_x: 50.0,
            end_y: 700.0,
            viewport_height: 1000.0,
        });
        assert_eq!(dl_down.offset.len(), 61);
        assert_eq!(dl_down.opacity[0], 0.3);
        assert!((dl_down.opacity[60] - 0.0).abs() < 1e-9);
        assert!(
            dl_down
                .transform
                .iter()
                .all(|t| !t.contains("NaN") && !t.contains("-0px"))
        );

        let dl_up = download_arc_sequence(&DownloadArcInput {
            start_x: 200.0,
            start_y: 700.0,
            end_x: 50.0,
            end_y: 650.0,
            viewport_height: 800.0,
        });
        assert_eq!(dl_up.transform.len(), 61);
    }

    #[test]
    fn visibility_placement_escaping_and_swipe() {
        assert!(!is_rect_visible(0.0, 0.0, 0.0, 0.0, 1280.0, 720.0));
        assert!(is_rect_visible(10.0, 10.0, 40.0, 40.0, 1280.0, 720.0));
        assert!(!is_rect_visible(10.0, 1281.0, 40.0, 1300.0, 1280.0, 720.0));
        assert!(!download_tabs_on_right(1, true));
        assert!(download_tabs_on_right(2, false));
        assert!(download_tabs_on_right(0, true));

        assert_eq!(
            panel_ui_position(true, false, false, None),
            "topleft topleft"
        );
        assert_eq!(
            panel_ui_position(false, true, true, None),
            "bottomright topright"
        );
        assert_eq!(
            panel_ui_position(false, false, false, Some("zen-unified-site-data-panel")),
            "bottomright topright"
        );
        assert_eq!(
            panel_ui_position(false, true, false, Some("unified-extensions-panel")),
            "bottomright topright"
        );
        assert_eq!(
            panel_ui_position(false, false, false, Some("other")),
            "bottomleft topleft"
        );
        assert_eq!(escape_xul_text("<a>&b>"), "&lt;a&gt;&amp;b&gt;");

        let zero_strip = swipe_update(10.0, 1.0, 4.0, 0.0);
        assert_eq!(zero_strip.translate_x, 4.0);
        assert!(zero_strip.clear_animated_backgrounds);
        assert_eq!(zero_strip.direction_update, Some("left"));

        assert_eq!(swipe_decide_action(0.0, true, true, false), None);
        assert_eq!(swipe_decide_action(-5.0, true, true, true), Some("library"));
        assert_eq!(
            swipe_decide_action(5.0, true, true, true),
            Some("add-space")
        );
        assert_eq!(swipe_direction(true, false, false), 1);
        assert_eq!(swipe_direction(true, true, false), -1);
        assert_eq!(swipe_direction(true, false, true), -1);

        let neg = add_swipe_progress(-0.2, true, false, 0.0);
        assert!(neg.progress < 0.0);
        let ready = add_swipe_progress(0.85, true, false, 0.9);
        assert!(ready.progress > 1.0);
        assert!(ready.toggled_ready);
        let unready = add_swipe_visuals(0.0, false, ready.progress);
        assert_eq!(unready.progress, 0.0);
        assert!(unready.toggled_ready);
    }
}
