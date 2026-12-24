// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Browser decisions shared by the native tests and Gecko's WebAssembly module.

use serde::Deserialize;
use serde_json::{Value, json};
use zen_core::split::{GridType, Node, Side, calculate_layout_tree};
use zen_routing::{Route, RoutingTable, TabOptions};
use zen_upstream as upstream;

#[cfg(target_arch = "wasm32")]
mod wasm;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Request {
    Route {
        uri: String,
        from_external: bool,
        table: RoutingTable,
    },
    CachedRoute {
        key: String,
        uri: String,
        from_external: bool,
        table: Option<RoutingTable>,
    },
    UseContainer {
        user_context_id: Option<u32>,
        from_external: bool,
        active_container: Option<u32>,
    },
    SkipTab {
        options: TabOptions,
        startup_ready: bool,
    },
    Matches {
        uri: String,
        route: Route,
    },
    Split {
        tabs: Vec<String>,
        grid_type: GridType,
    },
    Arrange {
        tree: Node,
    },
    Move {
        tree: Node,
        tab: String,
        target: String,
        side: Side,
    },
    Resize {
        tree: Node,
        path: Vec<usize>,
        index: usize,
        movement: f64,
        minimum: f64,
    },
    Boost {
        original: u32,
        accent: u32,
        rotation: f32,
        invert: bool,
        floor: u8,
    },
    UpdateSettings,
    ShowUpdate {
        version: String,
        last_version: String,
        testing: bool,
        enabled: bool,
    },
}

fn run(req: Request, regex: impl FnMut(&str, &str) -> bool) -> Result<Value, &'static str> {
    Ok(match req {
        Request::Route {
            uri,
            from_external,
            table,
        } => json!(table.route_uri_with_regex(&uri, from_external, regex)),
        Request::CachedRoute {
            key,
            uri,
            from_external,
            table,
        } => json!(zen_routing::cached_route_uri(
            key,
            table,
            &uri,
            from_external,
            regex
        )?),
        Request::UseContainer {
            user_context_id,
            from_external,
            active_container,
        } => json!(zen_routing::should_use_route_container(
            user_context_id,
            from_external,
            active_container
        )),
        Request::SkipTab {
            options,
            startup_ready,
        } => json!(options.skip(startup_ready)),
        Request::Matches { uri, route } => json!(route.matches_with_regex(&uri, regex)),
        Request::Split { tabs, grid_type } => json!(calculate_layout_tree(&tabs, grid_type)?),
        Request::Arrange { tree } => json!(tree.arrange()),
        Request::Move {
            mut tree,
            tab,
            target,
            side,
        } => {
            tree.move_pane(&tab, &target, side)?;
            json!(tree)
        }
        Request::Resize {
            mut tree,
            path,
            index,
            movement,
            minimum,
        } => {
            tree.resize(&path, index, movement, minimum)?;
            json!(tree)
        }
        Request::Boost {
            original,
            accent,
            rotation,
            invert,
            floor,
        } => json!(zen_core::boosts::resolve_color(
            original, accent, rotation, invert, floor
        )),
        Request::UpdateSettings => json!({
            "lastVersion": upstream::ZEN_UPDATE_PREF,
            "buildId": upstream::ZEN_BUILD_ID_PREF,
            "enabled": upstream::ZEN_UPDATE_SHOW,
            "timeout": upstream::ZEN_UPDATE_NOTIFICATION_TIMEOUT_MS,
        }),
        Request::ShowUpdate {
            version,
            last_version,
            testing,
            enabled,
        } => json!(upstream::show_update(
            &version,
            &last_version,
            testing,
            enabled
        )),
    })
}

pub fn dispatch(input: &[u8], regex: impl FnMut(&str, &str) -> bool) -> Vec<u8> {
    let result = serde_json::from_slice(input)
        .map_err(|_| "invalid Zen request")
        .and_then(|request| run(request, regex));
    let response = match result {
        Ok(value) => json!({ "value": value }),
        Err(error) => json!({ "error": error }),
    };
    response.to_string().into_bytes()
}
