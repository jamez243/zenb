// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure URL bar command ranking (`ZenUBResultsLearner.sys.mjs`) and site search
//! matching/formatting (`ZenSiteSearch.sys.mjs`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

pub const HALF_LIFE_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;
pub const HABIT_THRESHOLD: f64 = 0.5;
pub const FORGET_BELOW: f64 = 0.05;
pub const MAX_INPUT_LENGTH: usize = 24;
pub const MAX_INPUTS_PER_COMMAND: usize = 16;

const SEARCH_TERMS_PLACEHOLDER: &str = "{searchTerms}";

pub fn decayed(count: f64, last_used: f64, now: f64) -> f64 {
    count * 0.5_f64.powf((now - last_used).max(0.0) / HALF_LIFE_MS)
}

fn truncate_utf16(value: &str, max_units: usize) -> String {
    let mut units = 0usize;
    let mut end = 0usize;
    for ch in value.chars() {
        let ch_units = ch.len_utf16();
        if units + ch_units > max_units {
            break;
        }
        units += ch_units;
        end += ch.len_utf8();
    }
    value[..end].to_owned()
}

pub fn learner_record(
    inputs: &BTreeMap<String, [f64; 2]>,
    input: &str,
    now: f64,
) -> BTreeMap<String, [f64; 2]> {
    let mut next = inputs.clone();
    let key = truncate_utf16(&input.trim().to_lowercase(), MAX_INPUT_LENGTH);
    let base = next
        .get(&key)
        .map(|&[count, last_used]| decayed(count, last_used, now))
        .unwrap_or(0.0);
    next.insert(key, [base + 1.0, now]);

    let mut entries: Vec<(String, [f64; 2], f64)> = next
        .into_iter()
        .filter_map(|(k, entry)| {
            let score = decayed(entry[0], entry[1], now);
            (score >= FORGET_BELOW).then_some((k, entry, score))
        })
        .collect();
    entries.sort_by(|a, b| b.2.total_cmp(&a.2));
    entries.truncate(MAX_INPUTS_PER_COMMAND);
    entries
        .into_iter()
        .map(|(k, entry, _)| (k, entry))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RankResult {
    pub score: f64,
    pub habitual: bool,
}

pub fn learner_rank(inputs: &BTreeMap<String, [f64; 2]>, query: &str, now: f64) -> RankResult {
    let mut score = 0.0;
    let mut habit = 0.0;
    for (input, &[count, last_used]) in inputs {
        let typed_past = query.starts_with(input.as_str());
        if !typed_past && !input.starts_with(query) {
            continue;
        }
        let value = decayed(count, last_used, now);
        score += value;
        if typed_past && !input.is_empty() {
            habit += value;
        }
    }
    RankResult {
        score,
        habitual: habit >= HABIT_THRESHOLD,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSearchSite {
    pub id: String,
    pub name: String,
    pub domains: Vec<String>,
    pub keywords: Vec<String>,
    pub search_url: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInput {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub search_url_domain: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMatch {
    pub engine_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SiteSearchMatch {
    Site(SiteSearchSite),
    Engine(EngineMatch),
}

pub fn normalize_domain(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let without_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let without_www = without_scheme
        .strip_prefix("www.")
        .unwrap_or(without_scheme);
    without_www
        .strip_suffix('/')
        .unwrap_or(without_www)
        .to_owned()
}

pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub fn site_search_url(search_url: &str, query: &str) -> Result<String, &'static str> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let rest = search_url
            .strip_prefix("https://")
            .ok_or("site search URL must use https://")?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        return Ok(format!("https://{}/", &rest[..end]));
    }
    Ok(search_url.replacen(SEARCH_TERMS_PLACEHOLDER, &encode_uri_component(trimmed), 1))
}

pub fn match_site_search(
    typed: &str,
    value: &str,
    sites: &[SiteSearchSite],
    engines: &[EngineInput],
) -> Option<SiteSearchMatch> {
    let keyword = typed.trim().to_lowercase();
    let domain = normalize_domain(value);

    if !keyword.is_empty() {
        for site in sites {
            if site.keywords.iter().any(|k| k.to_lowercase() == keyword) {
                return Some(SiteSearchMatch::Site(site.clone()));
            }
        }
    }
    if !domain.is_empty() {
        for site in sites {
            if site.domains.iter().any(|d| normalize_domain(d) == domain) {
                return Some(SiteSearchMatch::Site(site.clone()));
            }
        }
    }
    if !keyword.is_empty() {
        for engine in engines {
            if engine.name.to_lowercase() == keyword
                || engine.aliases.iter().any(|a| a.to_lowercase() == keyword)
            {
                return Some(SiteSearchMatch::Engine(EngineMatch {
                    engine_name: engine.name.clone(),
                }));
            }
        }
    }
    if !domain.is_empty() {
        for engine in engines {
            if !engine.search_url_domain.is_empty()
                && normalize_domain(&engine.search_url_domain) == domain
            {
                return Some(SiteSearchMatch::Engine(EngineMatch {
                    engine_name: engine.name.clone(),
                }));
            }
        }
    }
    None
}

pub const EXACT_MATCH_SCORE: i64 = 1_000_000;
pub const PREFIX_MATCH_SCORE: i64 = 100_000;
pub const MINIMUM_QUERY_SCORE: i64 = 92;
pub const MINIMUM_PREFIXED_QUERY_SCORE: i64 = 30;

/// VS Code-style fuzzy scoring algorithm mirroring `ZenUBActionsProvider.sys.mjs`.
pub fn calculate_fuzzy_score(target: &str, query: &str) -> i64 {
    if target.is_empty() || query.is_empty() {
        return 0;
    }
    let t: Vec<u16> = target.to_lowercase().encode_utf16().collect();
    let q: Vec<u16> = query.to_lowercase().encode_utf16().collect();
    if q.is_empty() || q.len() > t.len() {
        return 0;
    }
    if t == q {
        return EXACT_MATCH_SCORE;
    }
    if t.starts_with(&q) {
        return PREFIX_MATCH_SCORE + q.len() as i64;
    }
    let mut score = 0i64;
    let mut query_index = 0usize;
    let mut last_match_index: Option<usize> = None;
    let mut consecutive = 0i64;
    for (target_index, &ch) in t.iter().enumerate() {
        if query_index < q.len() && ch == q[query_index] {
            let mut bonus = 10i64;
            if target_index == 0 || matches!(t[target_index - 1], 0x20 | 0x2d | 0x5f) {
                bonus += 15;
            }
            if target_index > 0 && last_match_index == Some(target_index - 1) {
                consecutive += 1;
                bonus += 20 * consecutive;
            } else {
                consecutive = 0;
            }
            if let Some(last) = last_match_index {
                let distance = (target_index - last) as i64;
                bonus -= (distance - 1).min(10);
            }
            score += bonus;
            last_match_index = Some(target_index);
            query_index += 1;
        }
    }
    if query_index == q.len() { score } else { 0 }
}

pub fn score_action_match(target: &str, query: &str, is_prefixed: bool) -> i64 {
    if is_prefixed && query.is_empty() {
        return 100;
    }
    let score = calculate_fuzzy_score(target, query);
    let min_score = if is_prefixed {
        MINIMUM_PREFIXED_QUERY_SCORE
    } else {
        MINIMUM_QUERY_SCORE
    };
    if score > min_score { score } else { 0 }
}

/// Mirrors `ZenUrlbarProviderSidebar`'s token match scoring using UTF-16 lengths.
pub fn sidebar_score(tokens: &[String], text: &str) -> f64 {
    let lower = text.to_lowercase();
    let lower_len = lower.encode_utf16().count();
    if lower_len == 0 || tokens.is_empty() || !tokens.iter().all(|t| lower.contains(t.as_str())) {
        return 0.0;
    }
    let total: usize = tokens.iter().map(|t| t.encode_utf16().count()).sum();
    total as f64 / lower_len as f64
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarFolderInput {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub user_icon: Option<String>,
    #[serde(default)]
    pub split_view_group: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarSpaceInput {
    pub uuid: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarFolderMatch {
    pub id: String,
    pub path: String,
    pub user_icon: Option<String>,
    pub score: f64,
    pub suggested_index: i64,
}

/// Matches sidebar folders by token score, building cycle-safe breadcrumbs.
pub fn sidebar_match_folders(
    folders: &[SidebarFolderInput],
    spaces: &[SidebarSpaceInput],
    tokens: &[String],
    max_results: i64,
) -> Vec<SidebarFolderMatch> {
    let mut positions: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut deduped: Vec<&SidebarFolderInput> = Vec::new();
    for folder in folders {
        if let Some(&pos) = positions.get(folder.id.as_str()) {
            deduped[pos] = folder;
        } else {
            positions.insert(folder.id.as_str(), deduped.len());
            deduped.push(folder);
        }
    }

    let mut matched: Vec<(&SidebarFolderInput, f64)> = deduped
        .iter()
        .copied()
        .filter(|f| !f.split_view_group)
        .filter_map(|f| {
            let name = f.name.as_deref().filter(|s| !s.is_empty())?;
            let score = sidebar_score(tokens, name);
            (score > 0.0).then_some((f, score))
        })
        .collect();
    matched.sort_by(|a, b| b.1.total_cmp(&a.1));

    matched
        .into_iter()
        .map(|(folder, score)| {
            let mut path = vec![folder.name.as_deref().unwrap_or("")];
            let mut seen = std::collections::HashSet::new();
            seen.insert(folder.id.as_str());
            let mut next_parent = folder.parent_id.as_deref();
            while let Some(pid) = next_parent {
                let Some(&pos) = positions.get(pid) else {
                    break;
                };
                if !seen.insert(pid) {
                    break;
                }
                let parent = deduped[pos];
                path.insert(0, parent.name.as_deref().unwrap_or(""));
                next_parent = parent.parent_id.as_deref();
            }
            if let Some(space_name) = spaces
                .iter()
                .find(|s| Some(s.uuid.as_str()) == folder.workspace_id.as_deref())
                .and_then(|s| s.name.as_deref())
                .filter(|s| !s.is_empty())
            {
                path.insert(0, space_name);
            }
            let suggested_index =
                1 + (((1.0 - score.min(1.0)) * (max_results as f64 - 2.0)) + 0.5).floor() as i64;
            SidebarFolderMatch {
                id: folder.id.clone(),
                path: path.join(" / "),
                user_icon: folder.user_icon.clone(),
                score,
                suggested_index,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarTabEntryInput {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarTabInput {
    #[serde(default)]
    pub zen_essential: bool,
    #[serde(default)]
    pub zen_workspace: Option<String>,
    #[serde(default)]
    pub zen_static_label: Option<String>,
    #[serde(default)]
    pub index: Option<i64>,
    #[serde(default)]
    pub user_context_id: u32,
    #[serde(default)]
    pub entries: Vec<SidebarTabEntryInput>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenTabEntry {
    pub user_context_id: u32,
    #[serde(default)]
    pub tab_group: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarTabMatch {
    pub url: String,
    pub title: String,
    pub user_context_id: u32,
    pub tab_group: serde_json::Value,
}

/// Mirrors `ZenUrlbarProviderSidebar.#addTabs`.
pub fn sidebar_match_tabs(
    tabs: &[SidebarTabInput],
    open_tabs_by_url: &std::collections::BTreeMap<String, Vec<OpenTabEntry>>,
    active_space: Option<&str>,
    current_page: Option<&str>,
    tokens: &[String],
    max_results: usize,
) -> Vec<SidebarTabMatch> {
    let mut matches = Vec::new();
    for tab in tabs {
        if !tab.zen_essential && tab.zen_workspace.as_deref() != active_space {
            continue;
        }
        let raw_idx = tab
            .index
            .filter(|&i| i != 0)
            .unwrap_or(tab.entries.len() as i64)
            - 1;
        let entry = if raw_idx >= 0 {
            tab.entries.get(raw_idx as usize)
        } else {
            None
        };
        let label = tab
            .zen_static_label
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| entry.and_then(|e| e.title.as_deref()))
            .unwrap_or("");
        if label.is_empty() || sidebar_score(tokens, label) == 0.0 {
            continue;
        }
        let Some(url) = entry
            .and_then(|e| e.url.as_deref())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if Some(url) == current_page {
            continue;
        }
        let Some(open_tab) = open_tabs_by_url.get(url).and_then(|list| {
            list.iter()
                .find(|o| o.user_context_id == tab.user_context_id)
        }) else {
            continue;
        };
        matches.push(SidebarTabMatch {
            url: url.to_owned(),
            title: label.to_owned(),
            user_context_id: tab.user_context_id,
            tab_group: open_tab.tab_group.clone(),
        });
        if max_results > 0 && matches.len() == max_results {
            break;
        }
    }
    matches
}

#[cfg(test)]
mod sidebar_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn scores_utf16_and_matches_folders_and_tabs() {
        let emoji_tokens = vec!["🚀".to_owned()];
        // "🚀 x" has UTF-16 length 4, "🚀" has UTF-16 length 2 => 0.5
        assert_eq!(sidebar_score(&emoji_tokens, "🚀 x"), 0.5);
        assert_eq!(sidebar_score(&[], "hello"), 0.0);
        assert_eq!(
            sidebar_score(&["zen".to_owned(), "miss".to_owned()], "zen docs"),
            0.0
        );

        let spaces = vec![SidebarSpaceInput {
            uuid: "ws1".to_owned(),
            name: Some("Work".to_owned()),
        }];
        let folders = vec![
            SidebarFolderInput {
                id: "f1".to_owned(),
                name: Some("zenfold".to_owned()),
                parent_id: None,
                workspace_id: Some("ws1".to_owned()),
                user_icon: None,
                split_view_group: false,
            },
            SidebarFolderInput {
                id: "f2".to_owned(),
                name: Some("zenfold archive".to_owned()),
                parent_id: Some("f1".to_owned()),
                workspace_id: Some("ws1".to_owned()),
                user_icon: Some("chrome://icon.svg".to_owned()),
                split_view_group: false,
            },
            SidebarFolderInput {
                id: "split".to_owned(),
                name: Some("zenfold".to_owned()),
                parent_id: None,
                workspace_id: Some("ws1".to_owned()),
                user_icon: None,
                split_view_group: true,
            },
            SidebarFolderInput {
                id: "cyc-a".to_owned(),
                name: Some("zenfold cyc".to_owned()),
                parent_id: Some("cyc-b".to_owned()),
                workspace_id: Some("ws1".to_owned()),
                user_icon: None,
                split_view_group: false,
            },
            SidebarFolderInput {
                id: "cyc-b".to_owned(),
                name: Some("parent".to_owned()),
                parent_id: Some("cyc-a".to_owned()),
                workspace_id: Some("ws1".to_owned()),
                user_icon: None,
                split_view_group: false,
            },
        ];
        let matched = sidebar_match_folders(&folders, &spaces, &["zenfold".to_owned()], 10);
        assert_eq!(matched.len(), 3);
        assert_eq!(matched[0].id, "f1");
        assert_eq!(matched[0].path, "Work / zenfold");
        assert_eq!(matched[0].suggested_index, 1);
        assert_eq!(matched[1].id, "cyc-a");
        assert_eq!(matched[1].path, "Work / parent / zenfold cyc");
        assert_eq!(matched[2].id, "f2");
        assert_eq!(matched[2].path, "Work / zenfold / zenfold archive");

        let tabs = vec![
            SidebarTabInput {
                zen_essential: false,
                zen_workspace: Some("ws1".to_owned()),
                zen_static_label: Some("Quarterly zeninvoices".to_owned()),
                index: Some(1),
                user_context_id: 2,
                entries: vec![SidebarTabEntryInput {
                    url: Some("https://example.com/inv".to_owned()),
                    title: Some("Old".to_owned()),
                }],
            },
            SidebarTabInput {
                zen_essential: true,
                zen_workspace: Some("ws2".to_owned()),
                zen_static_label: None,
                index: None,
                user_context_id: 0,
                entries: vec![SidebarTabEntryInput {
                    url: Some("https://example.com/current".to_owned()),
                    title: Some("zeninvoices current".to_owned()),
                }],
            },
            SidebarTabInput {
                zen_essential: false,
                zen_workspace: Some("ws2".to_owned()),
                zen_static_label: Some("zeninvoices other".to_owned()),
                index: Some(1),
                user_context_id: 0,
                entries: vec![SidebarTabEntryInput {
                    url: Some("https://example.com/inv".to_owned()),
                    title: None,
                }],
            },
        ];
        let open = BTreeMap::from([(
            "https://example.com/inv".to_owned(),
            vec![OpenTabEntry {
                user_context_id: 2,
                tab_group: serde_json::json!("grp-1"),
            }],
        )]);
        let tab_matches = sidebar_match_tabs(
            &tabs,
            &open,
            Some("ws1"),
            Some("https://example.com/current"),
            &["zeninvoices".to_owned()],
            10,
        );
        assert_eq!(tab_matches.len(), 1);
        assert_eq!(tab_matches[0].title, "Quarterly zeninvoices");
        assert_eq!(tab_matches[0].tab_group, serde_json::json!("grp-1"));
    }
}

pub const SPACES_PROVIDER_MAX_RESULTS: usize = 3;

/// Trims a URL to its bare domain in single-toolbar / little-window mode
/// after `BrowserUIUtils.removeSingleTrailingSlashFromURL` (`ZenUrlbarController.trimURL`).
pub fn trim_domain(url: &str) -> String {
    let stripped = if let Some(rest) = url.strip_prefix("https://") {
        rest.split('/').next().unwrap_or("")
    } else {
        url
    };
    stripped.strip_prefix("www.").unwrap_or(stripped).to_owned()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLinkWhereInput {
    pub url: String,
    #[serde(default)]
    pub current_url: Option<String>,
    #[serde(default)]
    pub url_host: Option<String>,
    #[serde(default)]
    pub current_host: Option<String>,
    pub open_where: String,
    pub is_pinned: bool,
    pub open_pinned_in_new_tab: bool,
}

/// Decides where a link opened from a tab should load
/// (`ZenUrlbarController.getOpenUILinkWhere`).
pub fn open_link_where(input: &OpenLinkWhereInput) -> String {
    if input.open_where == "current" && input.is_pinned && input.open_pinned_in_new_tab {
        let domain_match = input.url.starts_with("http")
            && input
                .current_url
                .as_deref()
                .is_some_and(|cur| cur.starts_with("http"))
            && input.url_host.is_some()
            && input.url_host == input.current_host;
        if !domain_match {
            return "tab".to_owned();
        }
    }
    input.open_where.clone()
}

/// Checks whether a `ZenURLBarClosed` event matches a close token
/// (`ZenUrlbarController.matchesCloseToken`).
pub fn matches_close_token(token_id: Option<f64>, event_close_seq: Option<f64>) -> bool {
    matches!(
        (token_id, event_close_seq),
        (Some(a), Some(b)) if a.is_finite() && b.is_finite() && a == b
    )
}

/// Whether the site data panel enables copying the URL (`ZenSiteDataPanel.#canCopyUrl`).
pub fn site_data_can_copy_url(scheme: Option<&str>) -> bool {
    scheme.is_some_and(|s| s.starts_with("http"))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityIdentityInput {
    pub is_secure_internal_ui: bool,
    pub has_extension_policy: bool,
    pub uri_has_host: bool,
    pub is_secure_connection: bool,
    pub is_cert_user_overridden: bool,
    pub is_cert_error_page: bool,
    pub is_about_https_only_error_page: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityIdentityOutput {
    pub hidden: bool,
    pub identity: Option<&'static str>,
    pub l10n_id: Option<&'static str>,
}

/// Resolves security row visibility, identity attribute, and l10n ID
/// (`ZenSiteDataPanel.#setSiteSecurityInfo`).
pub fn site_data_security_identity(input: &SecurityIdentityInput) -> SecurityIdentityOutput {
    if input.is_secure_internal_ui {
        return SecurityIdentityOutput {
            hidden: true,
            identity: None,
            l10n_id: None,
        };
    }
    if input.has_extension_policy {
        return SecurityIdentityOutput {
            hidden: false,
            identity: Some("extension"),
            l10n_id: Some("zen-site-data-security-info-extension"),
        };
    }
    if input.uri_has_host
        && input.is_secure_connection
        && !input.is_cert_user_overridden
        && !input.is_cert_error_page
        && !input.is_about_https_only_error_page
    {
        SecurityIdentityOutput {
            hidden: false,
            identity: Some("secure"),
            l10n_id: Some("zen-site-data-security-info-secure"),
        }
    } else {
        SecurityIdentityOutput {
            hidden: false,
            identity: Some("not-secure"),
            l10n_id: Some("zen-site-data-security-info-not-secure"),
        }
    }
}

/// Maps a site permission ID and numeric state to its Fluent label ID
/// (`ZenSiteDataPanel.#getPermissionStateLabelId`).
pub fn site_data_permission_state_l10n(
    id: &str,
    state: i32,
    allow: i32,
    block: i32,
    autoplay_blocked_all: i32,
) -> Option<&'static str> {
    if state == allow {
        if matches!(id, "site-protection" | "developer-mode") {
            Some("zen-site-data-protections-enabled")
        } else {
            Some("zen-site-data-setting-allow")
        }
    } else if state == block || state == autoplay_blocked_all {
        if matches!(id, "site-protection" | "developer-mode") {
            Some("zen-site-data-protections-disabled")
        } else {
            Some("zen-site-data-setting-block")
        }
    } else {
        None
    }
}

fn site_data_icon_class(base_id: &str) -> Option<&'static str> {
    match base_id {
        "install" => Some("zen-permission-extension-icon"),
        "site-protection" => Some("zen-permission-shield-icon"),
        "developer-mode" => Some("zen-permission-developer-icon"),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSitePermissionInput {
    pub id: String,
    pub state: i32,
    #[serde(default)]
    pub scope: Option<serde_json::Value>,
    #[serde(default)]
    pub origin_site: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteDataSharingInput {
    #[serde(default)]
    pub geo: bool,
    #[serde(default)]
    pub xr: bool,
    #[serde(default)]
    pub camera: Option<serde_json::Value>,
    #[serde(default)]
    pub microphone: Option<serde_json::Value>,
    #[serde(default)]
    pub screen: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteDataPermissionsInput {
    pub permissions: Vec<RawSitePermissionInput>,
    pub perm_key_delimiter: String,
    pub allow: i32,
    pub block: i32,
    pub prompt: i32,
    pub autoplay_blocked_all: i32,
    pub scope_request: serde_json::Value,
    pub scope_persistent: serde_json::Value,
    #[serde(default)]
    pub sharing: SiteDataSharingInput,
    #[serde(default)]
    pub scheme: Option<String>,
    #[serde(default)]
    pub has_protection_exception: bool,
    #[serde(default)]
    pub developer_mode_visible: bool,
    #[serde(default)]
    pub developer_mode_allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteDataPermissionItem {
    pub original_index: Option<usize>,
    pub base_id: String,
    pub id: String,
    pub state: i32,
    pub scope: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharing_state: Option<serde_json::Value>,
    pub state_attr: &'static str,
    pub icon_class: Option<&'static str>,
    pub state_l10n_id: Option<&'static str>,
}

fn split_perm_id<'a>(id: &'a str, delimiter: &str) -> (&'a str, Option<&'a str>) {
    if delimiter.is_empty() {
        return (id, None);
    }
    match id.split_once(delimiter) {
        Some((base, key)) => (base, Some(key)),
        None => (id, None),
    }
}

/// Filters, deduplicates, augments, and maps site permissions for display
/// (`ZenSiteDataPanel.#setSitePermissions`).
pub fn site_data_build_permissions(
    input: &SiteDataPermissionsInput,
) -> Vec<SiteDataPermissionItem> {
    let delim = input.perm_key_delimiter.as_str();
    let third_party_sites: std::collections::BTreeSet<&str> = input
        .permissions
        .iter()
        .filter_map(|perm| {
            let (base, key) = split_perm_id(&perm.id, delim);
            if matches!(base, "3rdPartyFrameStorage" | "3rdPartyStorage") {
                key
            } else {
                None
            }
        })
        .collect();

    struct WorkingPerm {
        original_index: Option<usize>,
        id: String,
        state: i32,
        scope: Option<serde_json::Value>,
        sharing_state: Option<serde_json::Value>,
    }

    let mut list: Vec<WorkingPerm> = input
        .permissions
        .iter()
        .enumerate()
        .filter(|(_, perm)| {
            let (base, _) = split_perm_id(&perm.id, delim);
            if base != "3rdPartyStorage" {
                return true;
            }
            perm.origin_site
                .as_deref()
                .is_some_and(|site| !third_party_sites.contains(site))
        })
        .map(|(idx, perm)| WorkingPerm {
            original_index: Some(idx),
            id: perm.id.clone(),
            state: perm.state,
            scope: perm.scope.clone(),
            sharing_state: None,
        })
        .collect();

    if input.sharing.geo && !list.iter().any(|perm| perm.id == "geo") {
        list.push(WorkingPerm {
            original_index: None,
            id: "geo".to_owned(),
            state: input.allow,
            scope: Some(input.scope_request.clone()),
            sharing_state: Some(serde_json::json!(true)),
        });
    }
    if input.sharing.xr && !list.iter().any(|perm| perm.id == "xr") {
        list.push(WorkingPerm {
            original_index: None,
            id: "xr".to_owned(),
            state: input.allow,
            scope: Some(input.scope_request.clone()),
            sharing_state: Some(serde_json::json!(true)),
        });
    }
    for (id, sharing_val) in [
        ("camera", &input.sharing.camera),
        ("microphone", &input.sharing.microphone),
        ("screen", &input.sharing.screen),
    ] {
        let Some(val) = sharing_val.as_ref().filter(|v| match v {
            serde_json::Value::Null | serde_json::Value::Bool(false) => false,
            serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
            serde_json::Value::String(s) => !s.is_empty(),
            _ => true,
        }) else {
            continue;
        };
        let found = list.iter().any(|perm| {
            let (base, _) = split_perm_id(&perm.id, delim);
            base == id && perm.state == input.allow
        });
        if !found {
            list.push(WorkingPerm {
                original_index: None,
                id: id.to_owned(),
                state: input.allow,
                scope: Some(input.scope_request.clone()),
                sharing_state: Some(val.clone()),
            });
        }
    }

    if matches!(input.scheme.as_deref(), Some("http" | "https" | "ftp")) {
        list.push(WorkingPerm {
            original_index: None,
            id: "site-protection".to_owned(),
            state: if input.has_protection_exception {
                input.block
            } else {
                input.allow
            },
            scope: Some(input.scope_persistent.clone()),
            sharing_state: None,
        });
    }
    if input.developer_mode_visible {
        list.push(WorkingPerm {
            original_index: None,
            id: "developer-mode".to_owned(),
            state: if input.developer_mode_allowed {
                input.allow
            } else {
                input.block
            },
            scope: Some(input.scope_persistent.clone()),
            sharing_state: None,
        });
    }

    list.into_iter()
        .filter_map(|perm| {
            let (base, _) = split_perm_id(&perm.id, delim);
            if matches!(base, "storage-access" | "3rdPartyStorage") || perm.state == input.prompt {
                return None;
            }
            let base_id = base.to_owned();
            let icon_class = site_data_icon_class(&base_id);
            let state_l10n_id = site_data_permission_state_l10n(
                &perm.id,
                perm.state,
                input.allow,
                input.block,
                input.autoplay_blocked_all,
            );
            let state_attr = if perm.state == input.allow {
                "allow"
            } else {
                "block"
            };
            Some(SiteDataPermissionItem {
                original_index: perm.original_index,
                base_id,
                id: perm.id,
                state: perm.state,
                scope: perm.scope,
                sharing_state: perm.sharing_state,
                state_attr,
                icon_class,
                state_l10n_id,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpacesProviderEntryInput {
    pub index: usize,
    pub label: String,
    #[serde(default)]
    pub search_text: Option<String>,
    pub pretty_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpacesProviderMatchInput {
    pub query: String,
    pub raw_search_string: String,
    pub is_space_search: bool,
    pub is_prefixed: bool,
    pub entries: Vec<SpacesProviderEntryInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpacesProviderMatch {
    pub index: usize,
    pub score: i64,
    pub result_query: String,
    pub source_kind: &'static str,
    pub suggested_index: usize,
}

/// Scores, sorts, slices, and formats matches for `ZenUBSpacesProvider.startQuery`.
pub fn match_spaces_and_folders(input: &SpacesProviderMatchInput) -> Vec<SpacesProviderMatch> {
    if input.query.is_empty() && !input.is_prefixed {
        return Vec::new();
    }
    let mut matches: Vec<(&SpacesProviderEntryInput, i64)> = input
        .entries
        .iter()
        .filter_map(|entry| {
            let target = entry.search_text.as_deref().unwrap_or(&entry.pretty_name);
            let score = score_action_match(target, &input.query, input.is_prefixed);
            (score != 0).then_some((entry, score))
        })
        .collect();
    matches.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
    if !input.is_prefixed {
        matches.truncate(SPACES_PROVIDER_MAX_RESULTS);
    }
    let source_kind = if input.is_space_search {
        "workspaces"
    } else {
        "zen_actions"
    };
    matches
        .into_iter()
        .enumerate()
        .map(|(idx, (entry, score))| {
            let result_query = if input.is_space_search {
                entry.pretty_name.clone()
            } else if input.is_prefixed {
                entry.label.clone()
            } else {
                input.raw_search_string.clone()
            };
            SpacesProviderMatch {
                index: entry.index,
                score,
                result_query,
                source_kind,
                suggested_index: 1 + idx,
            }
        })
        .collect()
}

#[cfg(test)]
mod wave7_tests {
    use super::*;

    #[test]
    fn trims_domain_routes_links_and_matches_close_tokens() {
        assert_eq!(
            trim_domain("https://www.zen-browser.app/docs"),
            "zen-browser.app"
        );
        assert_eq!(trim_domain("http://example.com"), "http://example.com");
        assert_eq!(trim_domain("www.example.com"), "example.com");

        assert_eq!(
            open_link_where(&OpenLinkWhereInput {
                url: "https://other.test/page".to_owned(),
                current_url: Some("https://pin.test/".to_owned()),
                url_host: Some("other.test".to_owned()),
                current_host: Some("pin.test".to_owned()),
                open_where: "current".to_owned(),
                is_pinned: true,
                open_pinned_in_new_tab: true,
            }),
            "tab"
        );
        assert_eq!(
            open_link_where(&OpenLinkWhereInput {
                url: "https://pin.test/sub".to_owned(),
                current_url: Some("https://pin.test/".to_owned()),
                url_host: Some("pin.test".to_owned()),
                current_host: Some("pin.test".to_owned()),
                open_where: "current".to_owned(),
                is_pinned: true,
                open_pinned_in_new_tab: true,
            }),
            "current"
        );

        assert!(matches_close_token(Some(7.0), Some(7.0)));
        assert!(!matches_close_token(Some(7.0), Some(8.0)));
        assert!(!matches_close_token(None, Some(7.0)));
        assert!(!matches_close_token(Some(f64::NAN), Some(f64::NAN)));
    }

    #[test]
    fn evaluates_site_data_and_spaces_provider() {
        assert!(site_data_can_copy_url(Some("https")));
        assert!(site_data_can_copy_url(Some("http")));
        assert!(!site_data_can_copy_url(Some("about")));
        assert!(!site_data_can_copy_url(None));

        let sec = site_data_security_identity(&SecurityIdentityInput {
            is_secure_internal_ui: false,
            has_extension_policy: false,
            uri_has_host: true,
            is_secure_connection: true,
            is_cert_user_overridden: false,
            is_cert_error_page: false,
            is_about_https_only_error_page: false,
        });
        assert_eq!(sec.identity, Some("secure"));
        assert!(!sec.hidden);

        let perms = site_data_build_permissions(&SiteDataPermissionsInput {
            permissions: vec![
                RawSitePermissionInput {
                    id: "3rdPartyFrameStorage^https://tracker.test".to_owned(),
                    state: 1,
                    scope: Some(serde_json::json!(1)),
                    origin_site: None,
                },
                RawSitePermissionInput {
                    id: "3rdPartyStorage^https://sub.tracker.test".to_owned(),
                    state: 1,
                    scope: Some(serde_json::json!(1)),
                    origin_site: Some("https://tracker.test".to_owned()),
                },
                RawSitePermissionInput {
                    id: "storage-access".to_owned(),
                    state: 1,
                    scope: None,
                    origin_site: None,
                },
                RawSitePermissionInput {
                    id: "desktop-notification".to_owned(),
                    state: 3,
                    scope: None,
                    origin_site: None,
                },
                RawSitePermissionInput {
                    id: "install".to_owned(),
                    state: 2,
                    scope: Some(serde_json::json!(2)),
                    origin_site: None,
                },
            ],
            perm_key_delimiter: "^".to_owned(),
            allow: 1,
            block: 2,
            prompt: 3,
            autoplay_blocked_all: 5,
            scope_request: serde_json::json!(1),
            scope_persistent: serde_json::json!(2),
            sharing: SiteDataSharingInput {
                geo: true,
                xr: true,
                camera: Some(serde_json::json!(1)),
                microphone: None,
                screen: None,
            },
            scheme: Some("https".to_owned()),
            has_protection_exception: false,
            developer_mode_visible: true,
            developer_mode_allowed: false,
        });
        let ids: Vec<&str> = perms.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "3rdPartyFrameStorage^https://tracker.test",
                "install",
                "geo",
                "xr",
                "camera",
                "site-protection",
                "developer-mode",
            ]
        );
        assert_eq!(perms[0].original_index, Some(0));
        assert_eq!(perms[1].icon_class, Some("zen-permission-extension-icon"));
        assert_eq!(perms[1].state_l10n_id, Some("zen-site-data-setting-block"));
        assert_eq!(
            perms[5].state_l10n_id,
            Some("zen-site-data-protections-enabled")
        );
        assert_eq!(
            perms[6].state_l10n_id,
            Some("zen-site-data-protections-disabled")
        );

        let matched = match_spaces_and_folders(&SpacesProviderMatchInput {
            query: "".to_owned(),
            raw_search_string: "".to_owned(),
            is_space_search: true,
            is_prefixed: true,
            entries: vec![
                SpacesProviderEntryInput {
                    index: 0,
                    label: "Switch to".to_owned(),
                    search_text: None,
                    pretty_name: "Work".to_owned(),
                },
                SpacesProviderEntryInput {
                    index: 1,
                    label: "Switch to".to_owned(),
                    search_text: None,
                    pretty_name: "Play".to_owned(),
                },
            ],
        });
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].result_query, "Work");
        assert_eq!(matched[0].source_kind, "workspaces");
        assert_eq!(matched[1].suggested_index, 2);

        let limited = match_spaces_and_folders(&SpacesProviderMatchInput {
            query: "work".to_owned(),
            raw_search_string: "Work".to_owned(),
            is_space_search: false,
            is_prefixed: false,
            entries: (0..5)
                .map(|i| SpacesProviderEntryInput {
                    index: i,
                    label: "Switch".to_owned(),
                    search_text: Some(format!("work{i}")),
                    pretty_name: format!("work{i}"),
                })
                .collect(),
        });
        assert_eq!(limited.len(), 3);
        assert_eq!(limited[0].source_kind, "zen_actions");
        assert_eq!(limited[0].result_query, "Work");
    }
}
