// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure media card formatting, visibility, PiP eligibility, seek math, and
//! stack layout helpers from `src/zen/media/ZenMediaController.sys.mjs`.

use serde::{Deserialize, Serialize};

pub const MAX_STACKED_CARDS: usize = 3;
pub const MAX_PEEK_LEVELS: usize = 2;
pub const MEDIA_POSITION_HIDE_DURATION_S: f64 = 900_000.0;

/// Mirrors `ZenMediaCard.formatSecondsToTime`.
pub fn format_seconds_to_time(seconds: Option<f64>) -> String {
    let Some(s) = seconds else {
        return "0:00".to_owned();
    };
    if !s.is_finite() || s == 0.0 {
        return "0:00".to_owned();
    }
    let ceiled = s.ceil();
    if ceiled <= 0.0 {
        return "0:00".to_owned();
    }
    let total = ceiled as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPositionSnapshot {
    pub hidden: bool,
    pub has_duration: bool,
    pub current_time: Option<String>,
    pub duration_time: Option<String>,
    pub progress: Option<f64>,
}

/// Evaluates whether the position bar should be hidden and computes formatted labels/progress.
pub fn position_snapshot(
    position: Option<f64>,
    duration: Option<f64>,
    duration_infinite: bool,
) -> MediaPositionSnapshot {
    let hidden = duration_infinite || duration.is_some_and(|d| d >= MEDIA_POSITION_HIDE_DURATION_S);
    if hidden {
        return MediaPositionSnapshot {
            hidden: true,
            has_duration: false,
            current_time: None,
            duration_time: None,
            progress: None,
        };
    }
    let Some(d) = duration.filter(|d| d.is_finite() && *d != 0.0) else {
        return MediaPositionSnapshot {
            hidden: false,
            has_duration: false,
            current_time: None,
            duration_time: None,
            progress: None,
        };
    };
    let pos = position.filter(|p| p.is_finite()).unwrap_or(0.0);
    MediaPositionSnapshot {
        hidden: false,
        has_duration: true,
        current_time: Some(format_seconds_to_time(Some(pos))),
        duration_time: Some(format_seconds_to_time(Some(d))),
        progress: Some((pos / d) * 100.0),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTickResult {
    pub position: f64,
    pub current_time: String,
    pub progress: f64,
}

/// Advances playback position by one 1-second tick scaled by `playback_rate`.
pub fn advance_position(position: f64, duration: f64, playback_rate: f64) -> MediaTickResult {
    let next = (position + playback_rate).min(duration);
    let progress = if duration.is_finite() && duration != 0.0 {
        (next / duration) * 100.0
    } else {
        0.0
    };
    MediaTickResult {
        position: next,
        current_time: format_seconds_to_time(Some(next)),
        progress,
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSeekResult {
    pub position: f64,
    pub formatted: String,
}

pub fn seek_position(percent: f64, duration: f64) -> MediaSeekResult {
    let position = (percent / 100.0) * duration;
    MediaSeekResult {
        position,
        formatted: format_seconds_to_time(Some(position)),
    }
}

pub fn can_pip(
    is_sharing: bool,
    total_pip_count: u32,
    total_pip_disabled: u32,
    respect_pip_disabled: bool,
) -> bool {
    !is_sharing && (total_pip_count == 1 || (total_pip_disabled > 0 && respect_pip_disabled))
}

pub fn card_should_be_visible(
    is_sharing: bool,
    is_pip_or_fullscreen: bool,
    selected_browser_id: i64,
    card_browser_id: i64,
) -> bool {
    is_sharing || (!is_pip_or_fullscreen && selected_browser_id != card_browser_id)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStackCard {
    pub index: usize,
    pub stack_overflow: bool,
    pub stacked_behind: bool,
    pub z_index: i64,
    pub peek_level: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStackLayout {
    pub cards: Vec<MediaStackCard>,
    pub stack_behind: usize,
}

pub fn compute_stack_layout(visible_count: usize) -> MediaStackLayout {
    let cards = (0..visible_count)
        .map(|index| MediaStackCard {
            index,
            stack_overflow: index >= MAX_STACKED_CARDS,
            stacked_behind: index > 0,
            z_index: 100 - index as i64,
            peek_level: index.min(MAX_PEEK_LEVELS),
        })
        .collect();
    let stacked_count = visible_count.min(MAX_STACKED_CARDS);
    let stack_behind = stacked_count.saturating_sub(1).min(MAX_PEEK_LEVELS);
    MediaStackLayout {
        cards,
        stack_behind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_time_and_handles_edge_cases() {
        assert_eq!(format_seconds_to_time(None), "0:00");
        assert_eq!(format_seconds_to_time(Some(0.0)), "0:00");
        assert_eq!(format_seconds_to_time(Some(-5.2)), "0:00");
        assert_eq!(format_seconds_to_time(Some(f64::NAN)), "0:00");
        assert_eq!(format_seconds_to_time(Some(f64::INFINITY)), "0:00");
        assert_eq!(format_seconds_to_time(Some(0.1)), "0:01");
        assert_eq!(format_seconds_to_time(Some(59.0)), "0:59");
        assert_eq!(format_seconds_to_time(Some(60.0)), "1:00");
        assert_eq!(format_seconds_to_time(Some(3599.2)), "1:00:00");
        assert_eq!(format_seconds_to_time(Some(3661.0)), "1:01:01");
    }

    #[test]
    fn position_tick_seek_visibility_and_pip() {
        assert!(position_snapshot(Some(10.0), Some(900_000.0), false).hidden);
        assert!(position_snapshot(Some(10.0), None, true).hidden);
        let zero = position_snapshot(Some(0.0), Some(0.0), false);
        assert!(!zero.hidden);
        assert!(!zero.has_duration);
        let active = position_snapshot(Some(30.0), Some(120.0), false);
        assert!(active.has_duration);
        assert_eq!(active.current_time.as_deref(), Some("0:30"));
        assert_eq!(active.duration_time.as_deref(), Some("2:00"));
        assert_eq!(active.progress, Some(25.0));

        let tick = advance_position(119.0, 120.0, 2.0);
        assert_eq!(tick.position, 120.0);
        assert_eq!(tick.current_time, "2:00");
        assert_eq!(tick.progress, 100.0);

        let seek = seek_position(50.0, 180.0);
        assert_eq!(seek.position, 90.0);
        assert_eq!(seek.formatted, "1:30");

        assert!(!can_pip(true, 1, 1, true));
        assert!(can_pip(false, 1, 0, false));
        assert!(!can_pip(false, 2, 0, true));
        assert!(can_pip(false, 0, 1, true));
        assert!(!can_pip(false, 0, 1, false));

        assert!(card_should_be_visible(true, true, 1, 1));
        assert!(!card_should_be_visible(false, true, 1, 2));
        assert!(!card_should_be_visible(false, false, 7, 7));
        assert!(card_should_be_visible(false, false, 7, 8));
    }

    #[test]
    fn stack_layout_matches_limits() {
        assert_eq!(compute_stack_layout(0).stack_behind, 0);
        assert_eq!(compute_stack_layout(1).stack_behind, 0);
        assert_eq!(compute_stack_layout(2).stack_behind, 1);
        assert_eq!(compute_stack_layout(3).stack_behind, 2);
        let five = compute_stack_layout(5);
        assert_eq!(five.stack_behind, 2);
        assert_eq!(five.cards.len(), 5);
        assert!(!five.cards[2].stack_overflow);
        assert!(five.cards[3].stack_overflow);
        assert!(!five.cards[0].stacked_behind);
        assert!(five.cards[1].stacked_behind);
        assert_eq!(five.cards[4].z_index, 96);
        assert_eq!(five.cards[4].peek_level, 2);
    }
}
