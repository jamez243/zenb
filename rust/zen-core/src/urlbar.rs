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
