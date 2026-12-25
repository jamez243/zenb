// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure RSS and GitHub live-folder helpers mirroring
//! `src/zen/live-folders/providers/RssLiveFolder.sys.mjs` and
//! `src/zen/live-folders/providers/GithubLiveFolder.sys.mjs`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;

/// Returns whether an XML document root element `localName` is a supported feed.
pub fn is_valid_rss_root(local_name: Option<&str>) -> bool {
    matches!(local_name, Some("rss" | "feed" | "RDF"))
}

/// Checks that `raw` is a syntactically valid `http://` or `https://` URL with a host.
pub fn is_http_or_https_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if host.is_empty()
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    if let Some(bracket_end) = host.find(']') {
        host.starts_with('[') && bracket_end > 1
    } else if let Some((h, p)) = host.rsplit_once(':') {
        !h.is_empty() && !h.contains(':') && (p.is_empty() || p.parse::<u16>().is_ok())
    } else {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RssItemCandidate {
    pub url: String,
    pub has_date: bool,
    #[serde(default)]
    pub date_ms: Option<f64>,
}

/// Returns indices of RSS/Atom/RDF items surviving URL scheme, date, range, and limit checks.
pub fn filter_rss_items(
    items: &[RssItemCandidate],
    time_range: f64,
    cutoff_time: f64,
    max_items: usize,
) -> Vec<usize> {
    let enforce_range = time_range != 0.0 && !time_range.is_nan();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            if item.url.is_empty() || !item.has_date || !is_http_or_https_url(&item.url) {
                return false;
            }
            if !enforce_range {
                return true;
            }
            item.date_ms
                .is_some_and(|ms| ms.is_finite() && ms >= cutoff_time)
        })
        .take(max_items)
        .map(|(index, _)| index)
        .collect()
}

fn rss_radio_option(
    key: &str,
    value: i64,
    current: i64,
    l10n_id: &str,
    l10n_args: Option<Value>,
) -> Value {
    let mut obj = json!({
        "type": "radio",
        "key": key,
        "value": value,
        "l10nId": l10n_id,
        "checked": current == value,
    });
    if let Some(args) = l10n_args {
        obj["l10nArgs"] = args;
    }
    obj
}

/// Builds the `options` menu descriptor for `nsRssLiveFolderProvider`.
pub fn rss_options(max_items: i64, time_range: i64) -> Value {
    let item_limit_options: Vec<Value> = [5_i64, 10, 25, 50]
        .into_iter()
        .map(|limit| {
            rss_radio_option(
                "maxItems",
                limit,
                max_items,
                "zen-live-folder-rss-option-item-limit-num",
                Some(json!({ "limit": limit })),
            )
        })
        .collect();

    let mut time_range_options = vec![
        rss_radio_option(
            "timeRange",
            0,
            time_range,
            "zen-live-folder-time-range-all-time",
            None,
        ),
        json!({ "type": "separator" }),
    ];
    for (unit, count, ms) in [
        ("hours", 1_i64, HOUR_MS),
        ("hours", 6, 6 * HOUR_MS),
        ("hours", 12, 12 * HOUR_MS),
        ("hours", 24, 24 * HOUR_MS),
        ("days", 3, 3 * DAY_MS),
    ] {
        let (l10n_id, l10n_args) = if unit == "days" {
            ("zen-live-folder-time-range-days", json!({ "days": count }))
        } else {
            (
                "zen-live-folder-time-range-hours",
                json!({ "hours": count }),
            )
        };
        time_range_options.push(rss_radio_option(
            "timeRange",
            ms,
            time_range,
            l10n_id,
            Some(l10n_args),
        ));
    }

    json!([
        {
            "l10nId": "zen-live-folder-rss-option-feed-url",
            "key": "feedURL",
        },
        {
            "l10nId": "zen-live-folder-rss-option-item-limit",
            "key": "maxItems",
            "options": item_limit_options,
        },
        {
            "l10nId": "zen-live-folder-rss-option-time-range",
            "key": "timeRange",
            "options": time_range_options,
        },
    ])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubQueryInput {
    #[serde(default)]
    pub folder_type: Option<String>,
    #[serde(default)]
    pub is_json_api: bool,
    #[serde(default)]
    pub author_me: bool,
    #[serde(default = "default_true")]
    pub assigned_me: bool,
    #[serde(default)]
    pub review_requested: bool,
    #[serde(default = "default_true")]
    pub include_drafts: bool,
    #[serde(default)]
    pub repo_excludes: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubQueryPlan {
    pub has_any_filter: bool,
    pub queries: Vec<String>,
}

/// Builds the GitHub search query strings for `nsGithubLiveFolderProvider`.
pub fn github_build_queries(input: &GithubQueryInput) -> GithubQueryPlan {
    let has_any_filter = input.author_me || input.assigned_me || input.review_requested;
    if !has_any_filter {
        return GithubQueryPlan {
            has_any_filter: false,
            queries: Vec::new(),
        };
    }

    let is_pr = input.folder_type.as_deref() == Some("pull-requests");
    let mut base_query = vec![
        if is_pr { "is:pr" } else { "is:issue" }.to_owned(),
        "is:open".to_owned(),
        "archived:false".to_owned(),
        "sort:updated-desc".to_owned(),
    ];
    if is_pr && !input.include_drafts {
        base_query.push("draft:false".to_owned());
    }
    for repo in &input.repo_excludes {
        let trimmed = repo.trim();
        if !trimmed.is_empty() {
            base_query.push(format!("-repo:{trimmed}"));
        }
    }

    let mut active_filters = Vec::new();
    if input.author_me {
        active_filters.push("author:@me");
    }
    if input.assigned_me {
        active_filters.push("assignee:@me");
    }
    if input.review_requested {
        active_filters.push("user-review-requested:@me");
    }

    let base = base_query.join(" ");
    let queries = if is_pr && !input.is_json_api {
        active_filters
            .into_iter()
            .map(|filter| format!("{base} {filter}"))
            .collect()
    } else {
        vec![format!("{base} ({})", active_filters.join(" OR "))]
    };

    GithubQueryPlan {
        has_any_filter: true,
        queries,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubOptionsInput {
    #[serde(default)]
    pub folder_type: Option<String>,
    #[serde(default)]
    pub author_me: bool,
    #[serde(default = "default_true")]
    pub assigned_me: bool,
    #[serde(default)]
    pub review_requested: bool,
    #[serde(default = "default_true")]
    pub include_drafts: bool,
    #[serde(default)]
    pub repos: Vec<String>,
    #[serde(default)]
    pub repo_excludes: Vec<String>,
}

/// Builds the `options` menu descriptor for `nsGithubLiveFolderProvider`.
pub fn github_options(input: &GithubOptionsInput) -> Value {
    let excluded: BTreeSet<&str> = input.repo_excludes.iter().map(String::as_str).collect();
    let mut union: Vec<&str> = input
        .repos
        .iter()
        .chain(input.repo_excludes.iter())
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    union.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });

    let mut repo_options: Vec<Value> = union
        .into_iter()
        .map(|repo| {
            json!({
                "l10nId": "zen-live-folder-github-option-repo",
                "l10nArgs": { "repo": repo },
                "key": "repoExclude",
                "value": repo,
                "type": "checkbox",
                "checked": !excluded.contains(repo),
            })
        })
        .collect();

    if !repo_options.is_empty() {
        repo_options.push(json!({ "type": "separator" }));
    }
    repo_options.push(json!({
        "l10nId": "zen-live-folder-github-option-repo-list-note",
        "disabled": true,
    }));

    let folder_type = input.folder_type.as_deref();
    let disabled = repo_options.len() < 4;

    json!([
        {
            "l10nId": "zen-live-folder-github-option-author-self",
            "key": "authorMe",
            "checked": input.author_me,
        },
        {
            "l10nId": "zen-live-folder-github-option-assigned-self",
            "key": "assignedMe",
            "checked": input.assigned_me,
        },
        {
            "l10nId": "zen-live-folder-github-option-review-requested",
            "key": "reviewRequested",
            "checked": input.review_requested,
            "hidden": folder_type == Some("issues"),
        },
        {
            "l10nId": "zen-live-folder-github-option-include-drafts",
            "key": "includeDrafts",
            "checked": input.include_drafts,
            "hidden": folder_type != Some("pull-requests"),
        },
        { "type": "separator" },
        {
            "l10nId": "zen-live-folder-github-option-repo-filter",
            "key": "repoExclude",
            "options": repo_options,
            "disabled": disabled,
        },
    ])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubIssueRef {
    pub repo: String,
    pub number: String,
}

/// Parses `^/([^/]+/[^/]+)/(?:issues|pull)/([0-9]+)` from a GitHub URL pathname.
pub fn github_parse_issue_path(pathname: &str) -> Option<GithubIssueRef> {
    let rest = pathname.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    let kind = parts.next()?;
    let num_part = parts.next()?;
    if owner.is_empty() || name.is_empty() || !matches!(kind, "issues" | "pull") {
        return None;
    }
    let digits_len = num_part.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    Some(GithubIssueRef {
        repo: format!("{owner}/{name}"),
        number: num_part[..digits_len].to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_rss_roots_and_urls() {
        assert!(is_valid_rss_root(Some("rss")));
        assert!(is_valid_rss_root(Some("feed")));
        assert!(is_valid_rss_root(Some("RDF")));
        assert!(!is_valid_rss_root(Some("html")));
        assert!(!is_valid_rss_root(None));

        assert!(is_http_or_https_url("https://example.com/good"));
        assert!(is_http_or_https_url("http://example.com/good"));
        assert!(!is_http_or_https_url("javascript:alert(1)"));
        assert!(!is_http_or_https_url("data:text/html,<script>"));
        assert!(!is_http_or_https_url("file:///etc/passwd"));
        assert!(!is_http_or_https_url("about:config"));
        assert!(!is_http_or_https_url(
            "chrome://browser/content/browser.xhtml"
        ));
        assert!(!is_http_or_https_url("not a url"));
        assert!(!is_http_or_https_url("https://"));
    }

    #[test]
    fn filters_rss_items_by_scheme_date_range_and_limit() {
        let items = vec![
            RssItemCandidate {
                url: "javascript:alert(1)".to_owned(),
                has_date: true,
                date_ms: Some(2000.0),
            },
            RssItemCandidate {
                url: "https://example.com/old".to_owned(),
                has_date: true,
                date_ms: Some(500.0),
            },
            RssItemCandidate {
                url: "https://example.com/bad-date".to_owned(),
                has_date: true,
                date_ms: None,
            },
            RssItemCandidate {
                url: "https://example.com/no-date".to_owned(),
                has_date: false,
                date_ms: Some(2000.0),
            },
            RssItemCandidate {
                url: "https://example.com/1".to_owned(),
                has_date: true,
                date_ms: Some(1500.0),
            },
            RssItemCandidate {
                url: "http://example.com/2".to_owned(),
                has_date: true,
                date_ms: Some(1800.0),
            },
            RssItemCandidate {
                url: "https://example.com/3".to_owned(),
                has_date: true,
                date_ms: Some(1900.0),
            },
        ];
        assert_eq!(filter_rss_items(&items, 1000.0, 1000.0, 2), vec![4, 5]);
        assert_eq!(
            filter_rss_items(&items, 0.0, 1000.0, 10),
            vec![1, 2, 4, 5, 6]
        );
    }

    #[test]
    fn builds_rss_and_github_options_and_queries() {
        let rss = rss_options(25, 6 * HOUR_MS);
        let limit_opts = rss[1]["options"].as_array().unwrap();
        assert_eq!(limit_opts.len(), 4);
        assert_eq!(limit_opts[2]["value"], 25);
        assert_eq!(limit_opts[2]["checked"], true);
        let time_opts = rss[2]["options"].as_array().unwrap();
        assert_eq!(time_opts.len(), 7);
        assert_eq!(time_opts[1]["type"], "separator");
        assert_eq!(time_opts[3]["checked"], true);

        let no_filter = github_build_queries(&GithubQueryInput {
            folder_type: Some("pull-requests".to_owned()),
            is_json_api: false,
            author_me: false,
            assigned_me: false,
            review_requested: false,
            include_drafts: true,
            repo_excludes: vec![],
        });
        assert!(!no_filter.has_any_filter);
        assert!(no_filter.queries.is_empty());

        let html_prs = github_build_queries(&GithubQueryInput {
            folder_type: Some("pull-requests".to_owned()),
            is_json_api: false,
            author_me: true,
            assigned_me: true,
            review_requested: false,
            include_drafts: false,
            repo_excludes: vec![" zen/a ".to_owned(), " ".to_owned()],
        });
        assert_eq!(
            html_prs.queries,
            vec![
                "is:pr is:open archived:false sort:updated-desc draft:false -repo:zen/a author:@me",
                "is:pr is:open archived:false sort:updated-desc draft:false -repo:zen/a assignee:@me",
            ]
        );

        let json_prs = github_build_queries(&GithubQueryInput {
            folder_type: Some("pull-requests".to_owned()),
            is_json_api: true,
            author_me: true,
            assigned_me: true,
            review_requested: true,
            include_drafts: false,
            repo_excludes: vec![],
        });
        assert_eq!(
            json_prs.queries,
            vec![
                "is:pr is:open archived:false sort:updated-desc draft:false (author:@me OR assignee:@me OR user-review-requested:@me)"
            ]
        );

        let gh_opts = github_options(&GithubOptionsInput {
            folder_type: Some("issues".to_owned()),
            author_me: true,
            assigned_me: false,
            review_requested: false,
            include_drafts: true,
            repos: vec!["b/repo".to_owned()],
            repo_excludes: vec!["a/repo".to_owned(), "b/repo".to_owned()],
        });
        assert_eq!(gh_opts[2]["hidden"], true);
        assert_eq!(gh_opts[3]["hidden"], true);
        assert_eq!(gh_opts[5]["disabled"], false);
        let repo_list = gh_opts[5]["options"].as_array().unwrap();
        assert_eq!(repo_list.len(), 4);
        assert_eq!(repo_list[0]["value"], "a/repo");
        assert_eq!(repo_list[0]["checked"], false);
        assert_eq!(repo_list[1]["value"], "b/repo");
        assert_eq!(repo_list[1]["checked"], false);

        assert_eq!(
            github_parse_issue_path("/zen-browser/desktop/issues/101"),
            Some(GithubIssueRef {
                repo: "zen-browser/desktop".to_owned(),
                number: "101".to_owned(),
            })
        );
        assert_eq!(
            github_parse_issue_path("/zen-browser/desktop/pull/102/files"),
            Some(GithubIssueRef {
                repo: "zen-browser/desktop".to_owned(),
                number: "102".to_owned(),
            })
        );
        assert_eq!(github_parse_issue_path("/owner/repo/discussions/5"), None);
    }
}

pub const DEFAULT_FETCH_INTERVAL_MS: u64 = 30 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileFetchResult {
    pub outdated_tab_indices: Vec<usize>,
    pub pruned_dismissed_ids: Vec<String>,
    pub new_item_indices: Vec<usize>,
}

/// Reconciles fetched live-folder items with existing tabs and dismissed IDs
/// (`ZenLiveFoldersManager.onLiveFolderFetch`).
pub fn reconcile_fetch(
    folder_id: &str,
    fetched_item_ids: &[String],
    existing_tab_item_ids: &[Option<String>],
    dismissed_items: &[String],
) -> ReconcileFetchResult {
    let prefix = format!("{folder_id}:");
    let composite_ids: Vec<String> = fetched_item_ids
        .iter()
        .map(|id| format!("{prefix}{id}"))
        .collect();
    let item_id_set: std::collections::BTreeSet<&str> =
        composite_ids.iter().map(String::as_str).collect();
    let dismissed_set: std::collections::BTreeSet<&str> =
        dismissed_items.iter().map(String::as_str).collect();

    let mut outdated_tab_indices = Vec::new();
    let mut existing_item_ids = std::collections::BTreeSet::new();
    for (idx, tab_item_id) in existing_tab_item_ids.iter().enumerate() {
        let Some(item_id) = tab_item_id.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        if !item_id_set.contains(item_id) {
            outdated_tab_indices.push(idx);
        } else {
            existing_item_ids.insert(item_id);
        }
    }

    // Only prune stale dismissals when the fetch returned at least one result,
    // matching upstream's guard against transient empty failures.
    let pruned_dismissed_ids = if !item_id_set.is_empty() {
        dismissed_items
            .iter()
            .filter(|id| id.starts_with(&prefix) && !item_id_set.contains(id.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let new_item_indices = composite_ids
        .iter()
        .enumerate()
        .filter_map(|(idx, composite)| {
            (!existing_item_ids.contains(composite.as_str())
                && !dismissed_set.contains(composite.as_str()))
            .then_some(idx)
        })
        .collect();

    ReconcileFetchResult {
        outdated_tab_indices,
        pruned_dismissed_ids,
        new_item_indices,
    }
}

/// Strips device-local bookkeeping fields from live folder state for sync
/// (`ZenLiveFoldersManager.getSyncableFolderData`).
pub fn syncable_folder_state(state: &Value) -> Value {
    let mut out = state.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.remove("lastFetched");
        obj.remove("lastErrorId");
    }
    out
}

fn is_js_falsy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f == 0.0 || f.is_nan()),
        Some(Value::String(s)) => s.is_empty(),
        _ => false,
    }
}

/// Applies JS `||=` defaults to live folder state
/// (`ZenLiveFoldersManager.#applyDefaultStateValues`).
pub fn apply_default_state_values(state: &Value) -> Value {
    let mut out = state.clone();
    if let Some(obj) = out.as_object_mut() {
        if is_js_falsy(obj.get("interval")) {
            obj.insert(
                "interval".to_owned(),
                Value::from(DEFAULT_FETCH_INTERVAL_MS),
            );
        }
        if is_js_falsy(obj.get("lastFetched")) {
            obj.insert("lastFetched".to_owned(), Value::from(0));
        }
        if is_js_falsy(obj.get("options")) {
            obj.insert("options".to_owned(), json!({}));
        }
    }
    out
}

/// Filters dismissed item IDs by folder prefix (`ZenLiveFoldersManager.deleteFolder` / `saveState`).
pub fn filter_dismissed_for_folder(
    folder_id: &str,
    dismissed_items: &[String],
    keep_matching: bool,
) -> Vec<String> {
    let prefix = format!("{folder_id}:");
    dismissed_items
        .iter()
        .filter(|id| id.starts_with(&prefix) == keep_matching)
        .cloned()
        .collect()
}

#[cfg(test)]
mod manager_tests {
    use super::*;

    #[test]
    fn reconciles_fetch_strips_sync_state_defaults_and_filters_dismissed() {
        let fetched = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let existing = vec![None, Some("f1:a".to_owned()), Some("f1:old".to_owned())];
        let dismissed = vec![
            "f1:b".to_owned(),
            "f1:stale".to_owned(),
            "f2:other".to_owned(),
        ];
        let res = reconcile_fetch("f1", &fetched, &existing, &dismissed);
        assert_eq!(res.outdated_tab_indices, vec![2]);
        assert_eq!(res.pruned_dismissed_ids, vec!["f1:stale"]);
        assert_eq!(res.new_item_indices, vec![2]);

        let empty_res = reconcile_fetch("f1", &[], &existing, &dismissed);
        assert_eq!(empty_res.outdated_tab_indices, vec![1, 2]);
        assert!(empty_res.pruned_dismissed_ids.is_empty());
        assert!(empty_res.new_item_indices.is_empty());

        let syncable = syncable_folder_state(&json!({
            "url": "https://feed.test",
            "lastFetched": 123,
            "lastErrorId": "err",
            "interval": 60000
        }));
        assert_eq!(
            syncable,
            json!({ "url": "https://feed.test", "interval": 60000 })
        );

        let defaulted = apply_default_state_values(&json!({
            "interval": 0,
            "lastFetched": null,
            "options": ""
        }));
        assert_eq!(defaulted["interval"], DEFAULT_FETCH_INTERVAL_MS);
        assert_eq!(defaulted["lastFetched"], 0);
        assert_eq!(defaulted["options"], json!({}));

        assert_eq!(
            filter_dismissed_for_folder("f1", &dismissed, false),
            vec!["f2:other"]
        );
        assert_eq!(
            filter_dismissed_for_folder("f1", &dismissed, true),
            vec!["f1:b", "f1:stale"]
        );
    }
}
