// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

pub mod navigation;

pub use navigation::{SkipType, TabOptions, cached_route_uri, should_use_route_container};

use serde::{Deserialize, Serialize};

pub const MOST_RECENT_SPACE_ROUTE: &str = "most-recent-space";
pub const LITTLE_WINDOW_ROUTE: &str = "little-window";

fn default_external_route() -> String {
    LITTLE_WINDOW_ROUTE.to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    #[serde(default)]
    pub id: Option<String>,
    pub reference: String,
    pub match_type: String,
    #[serde(default)]
    pub open_in: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingTable {
    #[serde(default = "default_external_route")]
    pub default_route_external: String,
    #[serde(default)]
    pub routes: Vec<Route>,
}

impl Default for RoutingTable {
    fn default() -> Self {
        Self {
            default_route_external: default_external_route(),
            routes: Vec::new(),
        }
    }
}

fn strip_prefix_ascii_ci<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

/// Removes leading/trailing whitespace, `http://`/`https://`, leading `www.`,
/// and at most one trailing `/`, matching `ZenSpaceRoutingManager.#normalizeURL`.
pub fn normalize_url(uri: &str) -> String {
    if uri.is_empty() {
        return String::new();
    }
    let mut clean = uri.trim();
    if let Some(rest) =
        strip_prefix_ascii_ci(clean, "https://").or_else(|| strip_prefix_ascii_ci(clean, "http://"))
    {
        clean = rest;
    }
    if let Some(rest) = strip_prefix_ascii_ci(clean, "www.") {
        clean = rest;
    }
    if let Some(rest) = clean.strip_suffix('/') {
        clean = rest;
    }
    clean.to_owned()
}

pub fn is_space_route(route: &str) -> bool {
    route != MOST_RECENT_SPACE_ROUTE && route != LITTLE_WINDOW_ROUTE
}

impl Route {
    pub fn matches_with_regex(
        &self,
        uri_string: &str,
        mut regex_match: impl FnMut(&str, &str) -> bool,
    ) -> bool {
        let reference_lower = self.reference.to_lowercase();
        if reference_lower.trim().is_empty() {
            return false;
        }
        match self.match_type.as_str() {
            "contains" => uri_string.to_lowercase().contains(&reference_lower),
            "equal-to" => {
                normalize_url(&uri_string.to_lowercase()) == normalize_url(&reference_lower)
            }
            "regex" => regex_match(&self.reference, uri_string),
            _ => false,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn matches(&self, uri_string: &str) -> bool {
        self.matches_with_regex(uri_string, native_regex_match)
    }
}

impl RoutingTable {
    pub fn route_uri_with_regex(
        &self,
        uri_string: &str,
        from_external: bool,
        mut regex_match: impl FnMut(&str, &str) -> bool,
    ) -> String {
        for route in &self.routes {
            if route.matches_with_regex(uri_string, &mut regex_match) {
                return route.open_in.clone();
            }
        }
        if from_external {
            self.default_route_external.clone()
        } else {
            MOST_RECENT_SPACE_ROUTE.to_owned()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn route_uri(&self, uri_string: &str, from_external: bool) -> String {
        self.route_uri_with_regex(uri_string, from_external, native_regex_match)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_regex_match(pattern: &str, uri: &str) -> bool {
    regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .is_ok_and(|re| re.is_match(uri))
}
