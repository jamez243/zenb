// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::cell::RefCell;

use serde::{Deserialize, Serialize};

use crate::RoutingTable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipType {
    None,
    SkippedTab,
    RestoredTab,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabOptions {
    #[serde(default)]
    pub skip_route: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tab_group: bool,
    #[serde(default)]
    pub from_external: bool,
}

impl TabOptions {
    pub fn skip(&self, startup_ready: bool) -> SkipType {
        if self.skip_route || self.pinned || self.tab_group {
            SkipType::SkippedTab
        } else if !startup_ready && !self.from_external {
            SkipType::RestoredTab
        } else {
            SkipType::None
        }
    }
}

/// Decides whether a matched route's container should override the tab's
/// inherited container (`ZenSpaceRoutingManager.shouldUseRouteContainer`).
pub fn should_use_route_container(
    user_context_id: Option<u32>,
    from_external: bool,
    active_container: Option<u32>,
) -> bool {
    if user_context_id.is_none() || from_external {
        return true;
    }
    active_container.is_some_and(|src| user_context_id == Some(src))
}

thread_local! {
    static CACHED_TABLE: RefCell<Option<(String, RoutingTable)>> = const { RefCell::new(None) };
}

/// Routes a URI against a cached routing table keyed by revision string,
/// updating the cache whenever `table` is supplied.
pub fn cached_route_uri(
    key: String,
    table: Option<RoutingTable>,
    uri: &str,
    from_external: bool,
    regex_match: impl FnMut(&str, &str) -> bool,
) -> Result<String, &'static str> {
    if let Some(table) = table {
        let result = table.route_uri_with_regex(uri, from_external, regex_match);
        CACHED_TABLE.with_borrow_mut(|slot| {
            *slot = Some((key, table));
        });
        return Ok(result);
    }
    CACHED_TABLE.with_borrow(|slot| match slot.as_ref() {
        Some((cached_key, table)) if *cached_key == key => {
            Ok(table.route_uri_with_regex(uri, from_external, regex_match))
        }
        _ => Err("routing table cache miss"),
    })
}
