// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure settings helpers for shortcuts, trigger formatting, and pane filtering.

use serde::{Deserialize, Serialize};

const FACE_REACH_PX: f64 = 5.0;
const FACE_HALF_REACH_DISTANCE_PX: f64 = 90.0;

fn norm_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

fn is_mac_modifier_symbol(ch: char) -> bool {
    matches!(ch, '⌃' | '⌥' | '⇧' | '⌘')
}

/// Splits a displayed shortcut into individual key caps
/// (`ZenSettingsShortcuts.shortcutKeys`).
pub fn shortcut_keys(shortcut: &str) -> Vec<String> {
    if shortcut.is_empty() {
        return Vec::new();
    }
    if shortcut.contains('+') && shortcut.encode_utf16().count() > 1 {
        let mut parts: Vec<&str> = shortcut.split('+').collect();
        if parts.last() == Some(&"") {
            let start = parts.len().saturating_sub(2);
            parts.truncate(start);
            parts.push("+");
        }
        return parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
    }
    let mut keys = Vec::new();
    let mut rest = shortcut;
    while rest.encode_utf16().count() > 1 {
        let Some(first) = rest.chars().next() else {
            break;
        };
        if !is_mac_modifier_symbol(first) {
            break;
        }
        keys.push(first.to_string());
        rest = &rest[first.len_utf8()..];
    }
    keys.push(rest.to_owned());
    keys
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointerLean {
    pub x: f64,
    pub y: f64,
}

/// Computes pixel-snapped lean offset for the shortcuts keycap mascot
/// (`ZenSettingsShortcuts.#followPointer`).
pub fn pointer_lean(dx: f64, dy: f64, dpr: f64) -> PointerLean {
    let lean = FACE_REACH_PX / (dx.hypot(dy) + FACE_HALF_REACH_DISTANCE_PX);
    let snap = |value: f64| -> f64 {
        if dpr > 0.0 && dpr.is_finite() {
            norm_zero((value * dpr).round() / dpr)
        } else {
            norm_zero(value)
        }
    };
    PointerLean {
        x: snap(dx * lean),
        y: snap(dy * lean),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictStateInput {
    pub has_row: bool,
    pub has_window: bool,
    pub has_shortcut: bool,
    pub is_internal: bool,
    pub conflicts_enabled: bool,
    pub site_permission_denied: bool,
    pub conflict_locked: bool,
    #[serde(default)]
    pub current_conflict: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictStateOutput {
    pub hidden: bool,
    pub value: Option<String>,
    pub disabled: bool,
    pub description_l10n_id: Option<String>,
}

/// Computes conflict dropdown visibility, value, disabled state, and description
/// l10n ID (`ZenSettingsShortcuts.#updateConflict`).
pub fn conflict_state(input: &ConflictStateInput) -> ConflictStateOutput {
    if !input.has_row || !input.has_window || !input.has_shortcut || input.is_internal {
        return ConflictStateOutput {
            hidden: true,
            value: None,
            disabled: false,
            description_l10n_id: None,
        };
    }
    let forced = input.site_permission_denied || input.conflict_locked;
    let value = if forced {
        "zen".to_owned()
    } else if !input.conflicts_enabled {
        "website".to_owned()
    } else {
        input
            .current_conflict
            .clone()
            .unwrap_or_else(|| "zen".to_owned())
    };
    let disabled = forced || !input.conflicts_enabled;
    let choice = if value == "ask" {
        "both"
    } else {
        value.as_str()
    };
    let description_l10n_id = if forced {
        "zen-settings-window-shortcuts-conflict-reserved-description".to_owned()
    } else {
        format!("zen-settings-window-shortcuts-conflict-{choice}-description")
    };
    ConflictStateOutput {
        hidden: false,
        value: Some(value),
        disabled,
        description_l10n_id: Some(description_l10n_id),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShortcutRowInput {
    pub label: String,
    pub shortcut: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShortcutSectionInput {
    pub rows: Vec<ShortcutRowInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutSectionFilterResult {
    pub visible: bool,
    pub row_visible: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutFilterOutput {
    pub sections: Vec<ShortcutSectionFilterResult>,
    pub any_match: bool,
}

/// Filters shortcuts sections by label or shortcut text
/// (`ZenSettingsShortcuts.#filterShortcuts`).
pub fn filter_shortcuts(query: &str, sections: &[ShortcutSectionInput]) -> ShortcutFilterOutput {
    let q = query.trim().to_lowercase();
    let mut any_match = false;
    let mut results = Vec::with_capacity(sections.len());
    for section in sections {
        let mut section_matches = false;
        let mut row_visible = Vec::with_capacity(section.rows.len());
        for row in &section.rows {
            let matches = q.is_empty()
                || row.label.to_lowercase().contains(&q)
                || row.shortcut.to_lowercase().contains(&q);
            row_visible.push(matches);
            section_matches |= matches;
        }
        any_match |= section_matches;
        results.push(ShortcutSectionFilterResult {
            visible: section_matches,
            row_visible,
        });
    }
    ShortcutFilterOutput {
        sections: results,
        any_match,
    }
}

/// Formats modifier trigger string for display (`ZenSettingsLinks.triggerDisplay`).
pub fn trigger_display(value: &str, is_mac: bool) -> Option<String> {
    let accel = if is_mac { "meta" } else { "ctrl" };
    let keys: Vec<String> = value
        .split('+')
        .map(|key| {
            let lowered = key.trim().to_lowercase();
            if lowered == "accel" {
                accel.to_owned()
            } else {
                lowered
            }
        })
        .collect();
    if keys
        .iter()
        .any(|key| !matches!(key.as_str(), "ctrl" | "alt" | "shift" | "meta"))
    {
        return None;
    }
    if keys.len() == 1 && keys[0] == "shift" {
        return Some("Shift".to_owned());
    }
    let ordered: [(&str, &str); 4] = if is_mac {
        [("ctrl", "⌃"), ("alt", "⌥"), ("shift", "⇧"), ("meta", "⌘")]
    } else {
        [
            ("ctrl", "Ctrl"),
            ("alt", "Alt"),
            ("shift", "Shift"),
            ("meta", "Meta"),
        ]
    };
    let sep = if is_mac { "" } else { "+" };
    let out: Vec<&str> = ordered
        .iter()
        .filter(|(k, _)| keys.iter().any(|item| item == k))
        .map(|(_, label)| *label)
        .collect();
    Some(out.join(sep))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsRowInput {
    pub hidden_within_group: bool,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsGroupInput {
    pub hidden_within_pane: bool,
    #[serde(default)]
    pub heading_text: Option<String>,
    pub full_text: String,
    pub rows: Vec<SettingsRowInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCategoryInput {
    pub name: String,
    pub label: String,
    pub hidden: bool,
    pub groups: Vec<SettingsGroupInput>,
    #[serde(default)]
    pub non_group_child_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsGroupFilterResult {
    pub miss: bool,
    pub row_miss: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCategoryFilterResult {
    pub pane_hidden: bool,
    pub category_miss: bool,
    pub non_group_children_miss: bool,
    pub groups: Vec<SettingsGroupFilterResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFilterOutput {
    pub words: Vec<String>,
    pub any_match: bool,
    pub categories: Vec<SettingsCategoryFilterResult>,
}

fn contains_all_words(text: &str, words: &[String]) -> bool {
    words.iter().all(|word| text.contains(word.as_str()))
}

/// Evaluates settings pane/group/row filtering (`ZenSettingsFilter`).
pub fn filter_panes(raw_query: &str, categories: &[SettingsCategoryInput]) -> SettingsFilterOutput {
    let words: Vec<String> = raw_query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut any_match = false;
    let mut results = Vec::with_capacity(categories.len());

    for category in categories {
        let label_matches = contains_all_words(&category.label.to_lowercase(), &words);
        let mut pane_matches = false;
        let mut non_group_children_miss = false;
        let mut group_results = Vec::new();

        if !category.hidden && category.name != "shortcuts" {
            let pane_words: &[String] = if label_matches { &[] } else { &words };
            group_results.reserve(category.groups.len());
            for group in &category.groups {
                if group.hidden_within_pane {
                    group_results.push(SettingsGroupFilterResult {
                        miss: true,
                        row_miss: vec![true; group.rows.len()],
                    });
                    continue;
                }
                let heading_matches = group
                    .heading_text
                    .as_deref()
                    .is_some_and(|heading| contains_all_words(&heading.to_lowercase(), pane_words));
                let show_all = group.rows.is_empty() || heading_matches;
                let mut group_matches =
                    show_all && contains_all_words(&group.full_text.to_lowercase(), pane_words);
                let mut row_miss = Vec::with_capacity(group.rows.len());
                for row in &group.rows {
                    let row_matches = !row.hidden_within_group
                        && (show_all || contains_all_words(&row.text.to_lowercase(), pane_words));
                    row_miss.push(!row_matches);
                    group_matches |= row_matches;
                }
                group_results.push(SettingsGroupFilterResult {
                    miss: !group_matches,
                    row_miss,
                });
                pane_matches |= group_matches;
            }
            non_group_children_miss = category.non_group_child_count > 0 && !pane_words.is_empty();
        }

        let category_miss = !pane_matches && !label_matches;
        any_match |= pane_matches;
        results.push(SettingsCategoryFilterResult {
            pane_hidden: !pane_matches,
            category_miss,
            non_group_children_miss,
            groups: group_results,
        });
    }

    SettingsFilterOutput {
        words,
        any_match,
        categories: results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_shortcuts_and_computes_lean() {
        assert_eq!(shortcut_keys("⇧⌘N"), vec!["⇧", "⌘", "N"]);
        assert_eq!(shortcut_keys("⌥⌘F12"), vec!["⌥", "⌘", "F12"]);
        assert_eq!(shortcut_keys("Ctrl+Shift+N"), vec!["Ctrl", "Shift", "N"]);
        assert_eq!(shortcut_keys("Ctrl++"), vec!["Ctrl", "+"]);
        assert_eq!(shortcut_keys("⌘"), vec!["⌘"]);
        assert!(shortcut_keys("").is_empty());

        let lean = pointer_lean(5000.0, -5000.0, 2.0);
        assert!(lean.x > 0.0 && lean.y < 0.0);
        assert!(lean.x.hypot(lean.y) < 6.0);
    }

    #[test]
    fn computes_conflict_state_and_filters_shortcuts() {
        let hidden = conflict_state(&ConflictStateInput {
            has_row: true,
            has_window: true,
            has_shortcut: true,
            is_internal: true,
            conflicts_enabled: true,
            site_permission_denied: false,
            conflict_locked: false,
            current_conflict: None,
        });
        assert!(hidden.hidden);

        let forced = conflict_state(&ConflictStateInput {
            has_row: true,
            has_window: true,
            has_shortcut: true,
            is_internal: false,
            conflicts_enabled: true,
            site_permission_denied: true,
            conflict_locked: false,
            current_conflict: Some("website".to_owned()),
        });
        assert!(!forced.hidden);
        assert!(forced.disabled);
        assert_eq!(forced.value.as_deref(), Some("zen"));
        assert_eq!(
            forced.description_l10n_id.as_deref(),
            Some("zen-settings-window-shortcuts-conflict-reserved-description")
        );

        let ask = conflict_state(&ConflictStateInput {
            has_row: true,
            has_window: true,
            has_shortcut: true,
            is_internal: false,
            conflicts_enabled: true,
            site_permission_denied: false,
            conflict_locked: false,
            current_conflict: Some("ask".to_owned()),
        });
        assert_eq!(
            ask.description_l10n_id.as_deref(),
            Some("zen-settings-window-shortcuts-conflict-both-description")
        );

        let filtered = filter_shortcuts(
            " compact ",
            &[ShortcutSectionInput {
                rows: vec![
                    ShortcutRowInput {
                        label: "Toggle Compact Mode".to_owned(),
                        shortcut: "Ctrl+Alt+C".to_owned(),
                    },
                    ShortcutRowInput {
                        label: "New Tab".to_owned(),
                        shortcut: "Ctrl+T".to_owned(),
                    },
                ],
            }],
        );
        assert!(filtered.any_match);
        assert_eq!(filtered.sections[0].row_visible, vec![true, false]);
    }

    #[test]
    fn formats_triggers_and_filters_panes() {
        assert_eq!(trigger_display("shift", false).as_deref(), Some("Shift"));
        assert_eq!(trigger_display("shift", true).as_deref(), Some("Shift"));
        assert_eq!(trigger_display("accel+shift", true).as_deref(), Some("⇧⌘"));
        assert_eq!(
            trigger_display("accel+shift", false).as_deref(),
            Some("Ctrl+Shift")
        );
        assert_eq!(
            trigger_display("meta+shift+alt+ctrl", true).as_deref(),
            Some("⌃⌥⇧⌘")
        );
        assert_eq!(trigger_display("none", false), None);

        let res = filter_panes(
            "dark theme",
            &[
                SettingsCategoryInput {
                    name: "appearance".to_owned(),
                    label: "Appearance".to_owned(),
                    hidden: false,
                    non_group_child_count: 1,
                    groups: vec![SettingsGroupInput {
                        hidden_within_pane: false,
                        heading_text: Some("Theme".to_owned()),
                        full_text: "Theme Dark mode".to_owned(),
                        rows: vec![
                            SettingsRowInput {
                                hidden_within_group: false,
                                text: "Dark theme color".to_owned(),
                            },
                            SettingsRowInput {
                                hidden_within_group: false,
                                text: "Font size".to_owned(),
                            },
                        ],
                    }],
                },
                SettingsCategoryInput {
                    name: "shortcuts".to_owned(),
                    label: "Shortcuts".to_owned(),
                    hidden: false,
                    non_group_child_count: 0,
                    groups: vec![],
                },
            ],
        );
        assert!(res.any_match);
        assert!(!res.categories[0].pane_hidden);
        assert_eq!(res.categories[0].groups[0].row_miss, vec![false, true]);
        assert!(res.categories[0].non_group_children_miss);
        assert!(res.categories[1].pane_hidden);
        assert!(res.categories[1].category_miss);
    }
}
