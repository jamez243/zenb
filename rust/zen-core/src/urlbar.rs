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
