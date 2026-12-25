// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure session-store backup ordering, window filtering, tab deduplication,
//! and migration selection logic from `src/zen/sessionstore/ZenSessionManager.sys.mjs`.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

const BROWSER_STARTUP_RESUME_SESSION: i32 = 3;

/// Compares strings by UTF-16 code units for exact parity with JS `Array.prototype.sort()`.
fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Orders session backup recovery candidates: `clean`, `recovery`, then
/// prefix-matched children in descending lexicographical (UTF-16) order.
pub fn backup_recovery_order(
    clean_path: &str,
    recovery_path: &str,
    prefix: &str,
    children: &[String],
) -> Vec<String> {
    let mut order = Vec::with_capacity(2 + children.len());
    order.push(clean_path.to_owned());
    order.push(recovery_path.to_owned());
    let mut dated: Vec<String> = children
        .iter()
        .filter(|file| file.starts_with(prefix))
        .cloned()
        .collect();
    dated.sort_by(|a, b| cmp_utf16(b, a));
    order.extend(dated);
    order
}

/// Builds the local-time bucketed session backup filename, clamping `hour_span` to `1..=24`.
pub fn backup_filename(year: i32, month: u32, day: u32, hour: u32, hour_span: i64) -> String {
    let span = hour_span.clamp(1, 24) as u32;
    let backup_hour = (hour / span) * span;
    format!("zen-sessions-{year}-{month:02}-{day:02}-{backup_hour:02}.jsonlz4")
}

/// Selects the oldest prefix-matched backups beyond `max_backups` for deletion.
pub fn backups_to_delete(prefix: &str, children: &[String], max_backups: i64) -> Vec<String> {
    let mut files: Vec<String> = children
        .iter()
        .filter(|file| file.starts_with(prefix))
        .cloned()
        .collect();
    files.sort_by(|a, b| cmp_utf16(a, b));
    let keep = max_backups.max(0) as usize;
    let excess = files.len().saturating_sub(keep);
    files.truncate(excess);
    files
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowFlags {
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub is_popup: bool,
    #[serde(default)]
    pub is_taskbar_tab: bool,
    #[serde(default)]
    pub is_zen_unsynced: bool,
    #[serde(default)]
    pub spaces_len: usize,
}

pub fn is_window_saveable(flags: &WindowFlags) -> bool {
    !flags.is_popup && !flags.is_taskbar_tab && !flags.is_zen_unsynced && flags.spaces_len > 0
}

pub fn is_normal_window(flags: &WindowFlags) -> bool {
    !flags.is_private && !flags.is_popup && !flags.is_taskbar_tab && !flags.is_zen_unsynced
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOnlyPinnedDecision {
    pub build_id_changed: bool,
    pub restore_only_pinned: bool,
}

/// Mirrors `nsZenSessionManager.#shouldRestoreOnlyPinned`.
pub fn should_restore_only_pinned(
    build_id: &str,
    last_build_id: &str,
    startup_page: i32,
    permanent_private_browsing: bool,
) -> RestoreOnlyPinnedDecision {
    if build_id != last_build_id {
        return RestoreOnlyPinnedDecision {
            build_id_changed: true,
            restore_only_pinned: false,
        };
    }
    RestoreOnlyPinnedDecision {
        build_id_changed: false,
        restore_only_pinned: startup_page != BROWSER_STARTUP_RESUME_SESSION
            || permanent_private_browsing,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncIdKind {
    Undefined,
    Null,
    String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTabSummary {
    pub win_idx: usize,
    pub tab_idx: usize,
    pub sync_id_kind: SyncIdKind,
    #[serde(default)]
    pub sync_id: Option<String>,
    #[serde(default)]
    pub zen_is_empty: bool,
    #[serde(default)]
    pub has_group_id: bool,
    #[serde(default)]
    pub has_split_view_id: bool,
    #[serde(default)]
    pub is_active_tab: bool,
    #[serde(default)]
    pub entries_len: usize,
    #[serde(default)]
    pub first_entry_url: Option<String>,
}

/// Whether a tab's collected data holds no real page state.
pub fn is_blank_tab_data(
    entries_len: usize,
    first_entry_url: Option<&str>,
    has_split_view_id: bool,
) -> bool {
    entries_len == 0
        || (entries_len == 1
            && match first_entry_url {
                Some("about:blank" | "about:privatebrowsing") => true,
                Some("about:home" | "about:newtab") => !has_split_view_id,
                _ => false,
            })
}

/// Mirrors `nsZenSessionManager.#shouldCollectTab`.
pub fn should_collect_tab(tab: &SessionTabSummary) -> bool {
    if tab.zen_is_empty && !tab.has_group_id {
        return false;
    }
    let has_sync_id = matches!(tab.sync_id_kind, SyncIdKind::String)
        && tab.sync_id.as_deref().is_some_and(|s| !s.is_empty());
    has_sync_id
        || !is_blank_tab_data(
            tab.entries_len,
            tab.first_entry_url.as_deref(),
            tab.has_split_view_id,
        )
}

/// Mirrors `nsZenSessionManager.#isBetterTabData` (gh-14004).
pub fn is_better_tab_data(candidate: &SessionTabSummary, kept: &SessionTabSummary) -> bool {
    let cand_blank = is_blank_tab_data(
        candidate.entries_len,
        candidate.first_entry_url.as_deref(),
        candidate.has_split_view_id,
    );
    let kept_blank = is_blank_tab_data(
        kept.entries_len,
        kept.first_entry_url.as_deref(),
        kept.has_split_view_id,
    );
    if cand_blank != kept_blank {
        return !cand_blank;
    }
    candidate.is_active_tab
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SyncKey<'a> {
    Undefined,
    Null,
    Str(&'a str),
}

impl<'a> SyncKey<'a> {
    fn from_tab(tab: &'a SessionTabSummary) -> Self {
        match tab.sync_id_kind {
            SyncIdKind::Undefined => Self::Undefined,
            SyncIdKind::Null => Self::Null,
            SyncIdKind::String => Self::Str(tab.sync_id.as_deref().unwrap_or("")),
        }
    }
}

/// Deduplicates session tabs by `zenSyncId` while matching JS `Map` key semantics
/// (`undefined`, `null`, and `""` are distinct) and preserving insertion order.
pub fn collect_used_tabs(tabs: &[SessionTabSummary]) -> Vec<[usize; 2]> {
    let mut positions: HashMap<SyncKey<'_>, usize> = HashMap::new();
    let mut kept: Vec<&SessionTabSummary> = Vec::new();
    for tab in tabs {
        if !should_collect_tab(tab) {
            continue;
        }
        let key = SyncKey::from_tab(tab);
        if let Some(&pos) = positions.get(&key) {
            if is_better_tab_data(tab, kept[pos]) {
                kept[pos] = tab;
            }
        } else {
            positions.insert(key, kept.len());
            kept.push(tab);
        }
    }
    kept.into_iter()
        .map(|tab| [tab.win_idx, tab.tab_idx])
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum MigrationWindowFallback {
    Keep,
    UseClosedWindow { index: usize },
    CreateEmpty,
}

/// Chooses the fallback window source in `#runStateMigration` after recovery/last/deferred states.
pub fn select_migration_window_fallback(
    has_windows: bool,
    closed_windows: &[WindowFlags],
) -> MigrationWindowFallback {
    if has_windows {
        return MigrationWindowFallback::Keep;
    }
    if let Some(index) = closed_windows
        .iter()
        .position(|win| !win.is_popup && !win.is_taskbar_tab && !win.is_private)
    {
        return MigrationWindowFallback::UseClosedWindow { index };
    }
    MigrationWindowFallback::CreateEmpty
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPin {
    #[serde(default)]
    pub uuid: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub edited_title: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum PinLabelAction {
    Leave,
    Clear,
    Set { title: String },
}

/// Maps each tab's `store_id` (`zenSyncId || zenPinnedId`) to its migrated static label action.
pub fn migrate_pin_static_labels(
    pins: &[MigrationPin],
    store_ids: &[Option<String>],
) -> Vec<PinLabelAction> {
    store_ids
        .iter()
        .map(|store_id| {
            let Some(id) = store_id.as_deref().filter(|s| !s.is_empty()) else {
                return PinLabelAction::Leave;
            };
            let Some(pin) = pins.iter().find(|pin| pin.uuid.as_deref() == Some(id)) else {
                return PinLabelAction::Leave;
            };
            if pin.edited_title
                && let Some(title) = &pin.title
            {
                PinLabelAction::Set {
                    title: title.clone(),
                }
            } else {
                PinLabelAction::Clear
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(
        win_idx: usize,
        tab_idx: usize,
        sync_id_kind: SyncIdKind,
        sync_id: Option<&str>,
        url: Option<&str>,
        is_active_tab: bool,
    ) -> SessionTabSummary {
        SessionTabSummary {
            win_idx,
            tab_idx,
            sync_id_kind,
            sync_id: sync_id.map(str::to_owned),
            zen_is_empty: false,
            has_group_id: false,
            has_split_view_id: false,
            is_active_tab,
            entries_len: usize::from(url.is_some()),
            first_entry_url: url.map(str::to_owned),
        }
    }

    #[test]
    fn backup_order_filename_and_pruning() {
        let children = vec![
            "other.json".to_owned(),
            "p/zen-sessions-2026-01-01-00.jsonlz4".to_owned(),
            "p/zen-sessions-2026-01-02-03.jsonlz4".to_owned(),
            "p/zen-sessions-2026-01-01-12.jsonlz4".to_owned(),
        ];
        assert_eq!(
            backup_recovery_order(
                "p/clean.jsonlz4",
                "p/recovery.baklz4",
                "p/zen-sessions-",
                &children
            ),
            vec![
                "p/clean.jsonlz4",
                "p/recovery.baklz4",
                "p/zen-sessions-2026-01-02-03.jsonlz4",
                "p/zen-sessions-2026-01-01-12.jsonlz4",
                "p/zen-sessions-2026-01-01-00.jsonlz4",
            ]
        );
        assert_eq!(
            backup_filename(2026, 3, 5, 14, 3),
            "zen-sessions-2026-03-05-12.jsonlz4"
        );
        assert_eq!(
            backup_filename(2026, 3, 5, 14, 0),
            "zen-sessions-2026-03-05-14.jsonlz4"
        );
        assert_eq!(
            backup_filename(2026, 3, 5, 23, 99),
            "zen-sessions-2026-03-05-00.jsonlz4"
        );
        assert_eq!(
            backups_to_delete("p/zen-sessions-", &children, 2),
            vec!["p/zen-sessions-2026-01-01-00.jsonlz4"]
        );
        assert_eq!(
            backups_to_delete("p/zen-sessions-", &children, 3),
            Vec::<String>::new()
        );
        assert_eq!(backups_to_delete("p/zen-sessions-", &children, -1).len(), 3);
    }

    #[test]
    fn window_flags_and_restore_policy() {
        let normal = WindowFlags {
            spaces_len: 1,
            ..Default::default()
        };
        assert!(is_window_saveable(&normal));
        assert!(is_normal_window(&normal));

        let no_spaces = WindowFlags::default();
        assert!(!is_window_saveable(&no_spaces));
        assert!(is_normal_window(&no_spaces));

        let priv_win = WindowFlags {
            is_private: true,
            spaces_len: 1,
            ..Default::default()
        };
        assert!(is_window_saveable(&priv_win));
        assert!(!is_normal_window(&priv_win));

        let popup = WindowFlags {
            is_popup: true,
            spaces_len: 1,
            ..Default::default()
        };
        assert!(!is_window_saveable(&popup));
        assert!(!is_normal_window(&popup));

        assert_eq!(
            should_restore_only_pinned("b2", "b1", 1, true),
            RestoreOnlyPinnedDecision {
                build_id_changed: true,
                restore_only_pinned: false,
            }
        );
        assert_eq!(
            should_restore_only_pinned("b2", "b2", 3, false),
            RestoreOnlyPinnedDecision {
                build_id_changed: false,
                restore_only_pinned: false,
            }
        );
        assert_eq!(
            should_restore_only_pinned("b2", "b2", 3, true),
            RestoreOnlyPinnedDecision {
                build_id_changed: false,
                restore_only_pinned: true,
            }
        );
        assert_eq!(
            should_restore_only_pinned("b2", "b2", 1, false),
            RestoreOnlyPinnedDecision {
                build_id_changed: false,
                restore_only_pinned: true,
            }
        );
    }

    #[test]
    fn tab_dedup_blankness_and_map_key_semantics() {
        assert!(is_blank_tab_data(0, None, false));
        assert!(is_blank_tab_data(1, Some("about:blank"), true));
        assert!(is_blank_tab_data(1, Some("about:privatebrowsing"), true));
        assert!(is_blank_tab_data(1, Some("about:home"), false));
        assert!(!is_blank_tab_data(1, Some("about:home"), true));
        assert!(is_blank_tab_data(1, Some("about:newtab"), false));
        assert!(!is_blank_tab_data(1, Some("about:newtab"), true));
        assert!(!is_blank_tab_data(2, Some("about:blank"), false));

        let mut empty_ungrouped = tab(
            0,
            0,
            SyncIdKind::String,
            Some("e1"),
            Some("https://a.test"),
            false,
        );
        empty_ungrouped.zen_is_empty = true;
        let mut empty_grouped = empty_ungrouped.clone();
        empty_grouped.tab_idx = 1;
        empty_grouped.has_group_id = true;

        let tabs = vec![
            empty_ungrouped,
            empty_grouped,
            tab(
                0,
                2,
                SyncIdKind::String,
                Some("t1"),
                Some("about:blank"),
                true,
            ),
            tab(
                1,
                0,
                SyncIdKind::String,
                Some("t1"),
                Some("https://real.test"),
                false,
            ),
            tab(
                1,
                1,
                SyncIdKind::String,
                Some("t1"),
                Some("about:blank"),
                true,
            ),
            tab(
                0,
                3,
                SyncIdKind::Undefined,
                None,
                Some("https://u1.test"),
                false,
            ),
            tab(0, 4, SyncIdKind::Null, None, Some("https://n1.test"), false),
            tab(
                0,
                5,
                SyncIdKind::String,
                Some(""),
                Some("https://s1.test"),
                false,
            ),
            tab(
                1,
                2,
                SyncIdKind::Undefined,
                None,
                Some("https://u2.test"),
                true,
            ),
            tab(
                1,
                3,
                SyncIdKind::Undefined,
                None,
                Some("about:blank"),
                false,
            ),
        ];
        // Insertion order preserved: e1 (grouped), t1 (replaced by [1,0]), undef (replaced by [1,2]), null, "".
        assert_eq!(
            collect_used_tabs(&tabs),
            vec![[0, 1], [1, 0], [1, 2], [0, 4], [0, 5]]
        );
    }

    #[test]
    fn migration_fallback_and_pin_labels() {
        let closed = vec![
            WindowFlags {
                is_private: true,
                ..Default::default()
            },
            WindowFlags {
                is_popup: true,
                ..Default::default()
            },
            WindowFlags {
                is_taskbar_tab: true,
                ..Default::default()
            },
            WindowFlags {
                is_zen_unsynced: true,
                ..Default::default()
            },
        ];
        assert_eq!(
            select_migration_window_fallback(true, &closed),
            MigrationWindowFallback::Keep
        );
        assert_eq!(
            select_migration_window_fallback(false, &closed),
            MigrationWindowFallback::UseClosedWindow { index: 3 }
        );
        assert_eq!(
            select_migration_window_fallback(false, &closed[..3]),
            MigrationWindowFallback::CreateEmpty
        );

        let pins = vec![
            MigrationPin {
                uuid: None,
                title: Some("Bad".to_owned()),
                edited_title: true,
            },
            MigrationPin {
                uuid: Some("p1".to_owned()),
                title: Some("Custom".to_owned()),
                edited_title: true,
            },
            MigrationPin {
                uuid: Some("p2".to_owned()),
                title: Some("Orig".to_owned()),
                edited_title: false,
            },
            MigrationPin {
                uuid: Some("p3".to_owned()),
                title: None,
                edited_title: true,
            },
            MigrationPin {
                uuid: Some("p1".to_owned()),
                title: Some("Shadowed".to_owned()),
                edited_title: true,
            },
        ];
        assert_eq!(
            migrate_pin_static_labels(
                &pins,
                &[
                    None,
                    Some(String::new()),
                    Some("p1".to_owned()),
                    Some("p2".to_owned()),
                    Some("p3".to_owned()),
                    Some("missing".to_owned()),
                ]
            ),
            vec![
                PinLabelAction::Leave,
                PinLabelAction::Leave,
                PinLabelAction::Set {
                    title: "Custom".to_owned(),
                },
                PinLabelAction::Clear,
                PinLabelAction::Clear,
                PinLabelAction::Leave,
            ]
        );
    }
}
