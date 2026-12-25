// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure keyboard shortcut normalization, binding comparison, and default
//! website-conflict rules from `src/zen/kbs/ZenKeyboardShortcuts.sys.mjs`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const CONFLICT_ZEN: &str = "zen";
pub const CONFLICT_WEBSITE: &str = "website";
pub const CONFLICT_ASK: &str = "ask";

pub const DEFAULT_CONFLICTS: &[(&str, &str)] = &[
    ("zen-copy-url", CONFLICT_ZEN),
    ("zen-copy-url-markdown", CONFLICT_ZEN),
    ("key_newNavigator", CONFLICT_ZEN),
    ("key_newNavigatorTab", CONFLICT_ZEN),
    ("key_privatebrowsing", CONFLICT_ZEN),
    ("key_close", CONFLICT_ZEN),
    ("key_closeWindow", CONFLICT_ZEN),
    ("key_restoreLastClosedTabOrWindowOrSession", CONFLICT_ZEN),
    ("goBackKb", CONFLICT_ZEN),
    ("goForwardKb", CONFLICT_ZEN),
    ("goBackKb2", CONFLICT_ZEN),
    ("goForwardKb2", CONFLICT_ZEN),
    ("focusURLBar", CONFLICT_ZEN),
    ("focusURLBar2", CONFLICT_ZEN),
    ("key_minimizeWindow", CONFLICT_ZEN),
    ("key_hideThisAppCmdMac", CONFLICT_ZEN),
    ("key_quitApplication", CONFLICT_ZEN),
    ("key_find", CONFLICT_WEBSITE),
    ("key_findAgain", CONFLICT_WEBSITE),
    ("key_findPrevious", CONFLICT_WEBSITE),
    ("key_findAgain2", CONFLICT_WEBSITE),
    ("key_findPrevious2", CONFLICT_WEBSITE),
    ("key_findSelection", CONFLICT_WEBSITE),
    ("key_selectAll", CONFLICT_WEBSITE),
    ("key_reload", CONFLICT_WEBSITE),
    ("key_reload_skip_cache", CONFLICT_WEBSITE),
    ("key_reload2", CONFLICT_WEBSITE),
    ("key_reload_skip_cache2", CONFLICT_WEBSITE),
    ("key_stop", CONFLICT_WEBSITE),
    ("key_stop_mac", CONFLICT_WEBSITE),
    ("key_fullZoomReduce", CONFLICT_WEBSITE),
    ("key_fullZoomEnlarge", CONFLICT_WEBSITE),
    ("key_fullZoomReset", CONFLICT_WEBSITE),
    ("key_savePage", CONFLICT_WEBSITE),
    ("key_openDownloads", CONFLICT_WEBSITE),
    ("showAllHistoryKb", CONFLICT_WEBSITE),
    ("key_gotoHistory", CONFLICT_WEBSITE),
    ("key_toggleReaderMode", CONFLICT_WEBSITE),
    ("viewBookmarksSidebarKb", CONFLICT_WEBSITE),
    ("addBookmarkAsKb", CONFLICT_WEBSITE),
    ("key_search", CONFLICT_WEBSITE),
    ("key_search2", CONFLICT_WEBSITE),
    ("key_viewInfo", CONFLICT_WEBSITE),
    ("key_viewSource", CONFLICT_WEBSITE),
    ("printKb", CONFLICT_WEBSITE),
    ("key_preferences", CONFLICT_WEBSITE),
    ("key_hideOtherAppsCmdMac", CONFLICT_WEBSITE),
    ("zen-workspace-forward", CONFLICT_WEBSITE),
    ("zen-workspace-backward", CONFLICT_WEBSITE),
    ("zen-close-all-unpinned-tabs", CONFLICT_WEBSITE),
    ("zen-library-toggle", CONFLICT_WEBSITE),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keycode: Option<String>,
}

pub fn normalize_modifiers(names: &[String], platform: &str) -> String {
    let is_mac = platform == "macosx";
    let mut out = BTreeSet::new();
    for raw in names {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => {
                out.insert(if is_mac { "control" } else { "accel" });
            }
            "accel" => {
                out.insert("accel");
            }
            "meta" => {
                if is_mac {
                    out.insert("accel");
                } else if platform != "win" {
                    out.insert("meta");
                }
            }
            "alt" => {
                out.insert("alt");
            }
            "shift" => {
                out.insert("shift");
            }
            _ => {}
        }
    }
    out.into_iter().collect::<Vec<_>>().join(",")
}

pub fn binding_from(
    names: &[String],
    key: Option<&str>,
    keycode: Option<&str>,
    platform: &str,
) -> KeyBinding {
    let modifiers = normalize_modifiers(names, platform);
    let mut binding = KeyBinding::default();
    if !modifiers.is_empty() {
        binding.modifiers = Some(modifiers);
    }
    if let Some(kc) = keycode.filter(|s| !s.is_empty()) {
        binding.keycode = Some(kc.to_uppercase());
    } else if let Some(k) = key.filter(|s| !s.is_empty()) {
        binding.key = Some(k.to_uppercase());
    }
    binding
}

pub fn same_binding(a: &KeyBinding, b: &KeyBinding, platform: &str) -> bool {
    let split = |m: &Option<String>| -> Vec<String> {
        m.as_deref()
            .map(|s| s.split(',').map(str::to_owned).collect())
            .unwrap_or_default()
    };
    normalize_modifiers(&split(&a.modifiers), platform)
        == normalize_modifiers(&split(&b.modifiers), platform)
        && a.key.as_deref().unwrap_or("").to_uppercase()
            == b.key.as_deref().unwrap_or("").to_uppercase()
        && a.keycode.as_deref().unwrap_or("").to_uppercase()
            == b.keycode.as_deref().unwrap_or("").to_uppercase()
}

pub fn default_conflict(id: &str) -> &'static str {
    DEFAULT_CONFLICTS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, value)| *value)
        .unwrap_or(CONFLICT_ASK)
}

pub fn default_conflicts() -> &'static [(&'static str, &'static str)] {
    DEFAULT_CONFLICTS
}
