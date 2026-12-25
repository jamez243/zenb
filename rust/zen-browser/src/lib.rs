// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Browser decisions shared by the native tests and Gecko's WebAssembly module.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};
use zen_core::gradient::{GradientColor, GradientContext};
use zen_core::kbs::KeyBinding;
use zen_core::little_window::{LittleWindowPosition, LittleWindowPositionInput};
use zen_core::live_folders::{GithubOptionsInput, GithubQueryInput, RssItemCandidate};
use zen_core::mods::ModStylesheetEntry;
use zen_core::share::ShareCachePruneInput;
use zen_core::split::{GridType, Inset, Node, Side, calculate_layout_tree};
use zen_core::sync::{ChildSequenceInput, TabIdentityInput, TabMaterialInput};
use zen_core::urlbar::{EngineInput, SiteSearchSite};
use zen_routing::{Route, RoutingTable, TabOptions};
use zen_upstream as upstream;

#[cfg(target_arch = "wasm32")]
mod wasm;

fn site_search_sites() -> Vec<SiteSearchSite> {
    upstream::SITE_SEARCH_SITES
        .iter()
        .map(|s| SiteSearchSite {
            id: s.id.to_owned(),
            name: s.name.to_owned(),
            domains: s.domains.iter().map(|d| (*d).to_owned()).collect(),
            keywords: s.keywords.iter().map(|k| (*k).to_owned()).collect(),
            search_url: s.search_url.to_owned(),
            color: s.color.to_owned(),
        })
        .collect()
}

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
        #[serde(default)]
        root_inset: Option<Inset>,
    },
    SplitResize {
        sizes: Vec<f64>,
        index: usize,
        movement: f64,
        minimum: f64,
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
    GradientShadedDark {
        rgb: [f64; 3],
    },
    GradientMixLinear {
        rgb1: [f64; 3],
        rgb2: [f64; 3],
        t: f64,
    },
    GradientMixOklab {
        rgb1: [f64; 3],
        rgb2: [f64; 3],
        t: f64,
    },
    GradientMixBase {
        rgb1: [f64; 3],
        rgb2: [f64; 3],
        t: f64,
        via: Option<[f64; 3]>,
    },
    GradientLuminance {
        rgb: [f64; 3],
    },
    GradientContrastRatio {
        rgb1: [f64; 3],
        rgb2: [f64; 3],
    },
    GradientBlendColors {
        rgb1: [f64; 3],
        rgb2: [f64; 3],
        percentage: f64,
    },
    GradientBuild {
        colors: Vec<GradientColor>,
        for_toolbar: bool,
        ctx: GradientContext,
    },
    GradientShouldBeDark {
        accent: [f64; 3],
        ctx: GradientContext,
    },
    GradientAccentColor {
        accent: [f64; 3],
        is_dark_mode: bool,
        window_is_dark: bool,
    },
    GradientTitleColors {
        accent: [f64; 3],
    },
    GradientToolbarTextStyles {
        accent: [f64; 3],
        is_dark_mode: bool,
    },
    GradientHslToRgb {
        h: f64,
        s: f64,
        l: f64,
    },
    GradientRgbToHsl {
        r: f64,
        g: f64,
        b: f64,
    },
    GradientHsbToRgb {
        hue: f64,
        saturation: f64,
        brightness: f64,
    },
    GradientHexToRgb {
        hex: String,
    },
    GradientInitialPosition {
        rgb: [f64; 3],
    },
    GradientPrimaryColorIndex {
        is_primary: Vec<bool>,
    },
    GradientInterpolateWavePath {
        progress: f64,
    },
    LearnerRecord {
        inputs: BTreeMap<String, [f64; 2]>,
        input: String,
        now: f64,
    },
    LearnerRank {
        inputs: BTreeMap<String, [f64; 2]>,
        query: String,
        now: f64,
    },
    SiteSearchById {
        id: String,
    },
    SiteSearchMatch {
        typed: String,
        value: String,
        #[serde(default)]
        engines: Vec<EngineInput>,
    },
    SiteSearchUrl {
        search_url: String,
        query: String,
    },
    KbsNormalizeModifiers {
        names: Vec<String>,
        platform: String,
    },
    KbsBindingFrom {
        names: Vec<String>,
        key: Option<String>,
        keycode: Option<String>,
        platform: String,
    },
    KbsSameBinding {
        a: KeyBinding,
        b: KeyBinding,
        platform: String,
    },
    KbsDefaultConflict {
        id: String,
    },
    KbsDefaultConflicts,
    BoostIsValidDomain {
        domain: String,
    },
    BoostSanitizeCss {
        css: String,
    },
    BoostIsSafeSelector {
        selector: String,
    },
    BoostSanitizeFilename {
        name: String,
    },
    BoostEmptyData,
    BoostFromShared {
        data: Value,
        name: Option<String>,
    },
    ShareParseUrl {
        spec: String,
        base_url: String,
    },
    ShareValidateDoc {
        doc: Value,
    },
    ShareHashDoc {
        doc: Value,
        name: Option<String>,
    },
    SharePruneCache {
        entries: Vec<ShareCachePruneInput>,
        now_ms: f64,
    },
    ShareHttpErrorCode {
        status: u16,
    },
    ShareIsShareableUrl {
        url: String,
    },
    ShareIsShareableIcon {
        icon: String,
    },
    ShareIsFolderIcon {
        icon: String,
    },
    ShareSerializeIcon {
        icon: Option<String>,
    },
    ShareParseCssColor {
        value: String,
    },
    ShareSerializeTheme {
        theme: Value,
    },
    ShareCreateErrorDesc {
        code: Option<String>,
    },
    ShareImportErrorDesc {
        code: Option<String>,
    },
    SyncIconUrl {
        icon: Option<String>,
    },
    SyncCanonicalJson {
        raw_json: String,
    },
    SyncRecordDigest {
        kind: String,
        raw_data_json: String,
    },
    SyncDiff {
        uploaded: BTreeMap<String, String>,
        current: BTreeMap<String, String>,
        pending: Vec<String>,
        applied_at_stamp: Vec<String>,
    },
    SyncBuiltinId {
        guid: Option<String>,
    },
    SyncTabMaterial {
        tab: TabMaterialInput,
    },
    SyncTabSyncable {
        tab: TabMaterialInput,
        sync_normal_tabs: bool,
    },
    SyncTabIdentity {
        input: TabIdentityInput,
    },
    SyncChildSequence {
        input: ChildSequenceInput,
    },
    ActionFuzzyScore {
        target: String,
        query: String,
    },
    ActionScore {
        target: String,
        query: String,
        is_prefixed: bool,
    },
    ModSanitizeName {
        name: Option<String>,
    },
    ModSanitizeProp {
        property: Option<String>,
    },
    ModCompareVersions {
        v1: String,
        v2: String,
    },
    ModApiUrl {
        mod_id: String,
    },
    ModValidateAssetUrl {
        url: String,
    },
    ModFilterPreferences {
        preferences: Vec<Value>,
        current_os: String,
    },
    ModBuildStylesheet {
        timestamp: String,
        mods: Vec<ModStylesheetEntry>,
    },
    RssValidRoot {
        local_name: Option<String>,
    },
    RssIsHttpUrl {
        url: String,
    },
    RssFilterItems {
        items: Vec<RssItemCandidate>,
        time_range: f64,
        cutoff_time: f64,
        max_items: usize,
    },
    RssOptions {
        max_items: i64,
        time_range: i64,
    },
    GithubBuildQueries {
        input: GithubQueryInput,
    },
    GithubOptions {
        input: GithubOptionsInput,
    },
    GithubParseIssuePath {
        pathname: String,
    },
    MigrationParseArcSidebar {
        sidebar: Value,
    },
    MigrationFilterArcPlan {
        plan: Value,
        profile_id: String,
    },
    MigrationSpaceThemeFromArc {
        theme: Value,
        is_macos: bool,
    },
    MigrationBookmarkTreeToItems {
        children: Value,
        type_folder: i64,
        type_bookmark: i64,
    },
    GoogleSapisidAuth {
        ts_ms: i64,
        origin: String,
        #[serde(default)]
        sapisid: Option<String>,
        #[serde(default)]
        sapisid_1p: Option<String>,
        #[serde(default)]
        sapisid_3p: Option<String>,
    },
    GoogleCalendarUsableKey {
        key: String,
    },
    GoogleCalendarSelectCalendars {
        items: Vec<Value>,
        #[serde(default)]
        fallback_email: Option<String>,
    },
    GoogleCalendarMergeEvents {
        lists: Vec<Vec<Value>>,
        now_ms: f64,
        end_ms: f64,
    },
    CalendarIsWebUrl {
        url: String,
    },
    CalendarFindAccountEmail {
        html: String,
    },
    CalendarParseEvents {
        payload: Value,
        #[serde(default)]
        local_times: BTreeMap<String, f64>,
    },
    GoogleIntegrationScope {
        app: String,
        file_path: String,
        query: String,
    },
    GmailMessageId {
        href: String,
    },
    GmailParseInboxFeed {
        xml: String,
    },
    GithubParsePullUrl {
        file_path: String,
    },
    GithubAuthorName {
        #[serde(default)]
        login: Option<String>,
    },
    GithubPullItem {
        pr: Value,
    },
    FigmaParseRecentFiles {
        json: Value,
    },
    NotionWorkspacesOf {
        json: Value,
    },
    NotionParseRecentPages {
        json: Value,
    },
    NotionItemUrl {
        origin: String,
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        title: Option<String>,
    },
    LibraryExtensionOf {
        #[serde(default)]
        file_name: Option<String>,
    },
    LibraryMediaKindOf {
        content_type: String,
        extension: String,
    },
    LibraryFileGroupOf {
        content_type: String,
        extension: String,
    },
    LibraryCanDrawThumbnail {
        content_type: String,
    },
    LibraryBlockedL10nId {
        #[serde(default)]
        verdict: Option<String>,
        uncommon: String,
        insecure: String,
        unwanted: String,
    },
    LibraryCanRetryDownload {
        stopped: bool,
        succeeded: bool,
        blocked: bool,
        canceled: bool,
        has_error: bool,
    },
    LibraryFormatTransferText {
        current: String,
        current_unit: String,
        #[serde(default)]
        total_value: Option<String>,
        #[serde(default)]
        total_unit: Option<String>,
        has_progress: bool,
        #[serde(default)]
        rate: String,
        #[serde(default)]
        time_left: String,
    },
    LittleWindowSize {
        #[serde(default)]
        stored_width: Option<String>,
        #[serde(default)]
        stored_height: Option<String>,
        #[serde(default)]
        avail_width: Option<f64>,
        #[serde(default)]
        avail_height: Option<f64>,
    },
    LittleWindowPosition {
        input: LittleWindowPositionInput,
    },
    LittleWindowFeatures {
        width: f64,
        height: f64,
        #[serde(default)]
        position: Option<LittleWindowPosition>,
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
        Request::Arrange { tree, root_inset } => {
            json!(tree.arrange_from(root_inset.unwrap_or(Inset::FULL)))
        }
        Request::SplitResize {
            sizes,
            index,
            movement,
            minimum,
        } => json!(zen_core::split::resize_sizes(
            &sizes, index, movement, minimum
        )?),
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
        Request::GradientShadedDark { rgb } => json!(zen_core::gradient::shaded_dark_tone(rgb)),
        Request::GradientMixLinear { rgb1, rgb2, t } => {
            json!(zen_core::gradient::mix_in_linear(rgb1, rgb2, t))
        }
        Request::GradientMixOklab { rgb1, rgb2, t } => {
            json!(zen_core::gradient::mix_in_oklab(rgb1, rgb2, t))
        }
        Request::GradientMixBase { rgb1, rgb2, t, via } => {
            json!(zen_core::gradient::mix_base(rgb1, rgb2, t, via))
        }
        Request::GradientLuminance { rgb } => json!(zen_core::gradient::luminance(rgb)),
        Request::GradientContrastRatio { rgb1, rgb2 } => {
            json!(zen_core::gradient::contrast_ratio(rgb1, rgb2))
        }
        Request::GradientBlendColors {
            rgb1,
            rgb2,
            percentage,
        } => json!(zen_core::gradient::blend_colors(rgb1, rgb2, percentage)),
        Request::GradientBuild {
            colors,
            for_toolbar,
            ctx,
        } => json!(zen_core::gradient::build_gradient(
            &colors,
            for_toolbar,
            &ctx
        )),
        Request::GradientShouldBeDark { accent, ctx } => {
            json!(zen_core::gradient::should_be_dark_mode(accent, &ctx))
        }
        Request::GradientAccentColor {
            accent,
            is_dark_mode,
            window_is_dark,
        } => json!(zen_core::gradient::accent_color_for_ui(
            accent,
            is_dark_mode,
            window_is_dark
        )),
        Request::GradientTitleColors { accent } => json!(zen_core::gradient::title_colors(accent)),
        Request::GradientToolbarTextStyles {
            accent,
            is_dark_mode,
        } => json!(zen_core::gradient::toolbar_text_styles(
            accent,
            is_dark_mode
        )),
        Request::GradientHslToRgb { h, s, l } => json!(zen_core::gradient::hsl_to_rgb(h, s, l)),
        Request::GradientRgbToHsl { r, g, b } => json!(zen_core::gradient::rgb_to_hsl(r, g, b)),
        Request::GradientHsbToRgb {
            hue,
            saturation,
            brightness,
        } => json!(zen_core::gradient::hsb_to_rgb(hue, saturation, brightness)),
        Request::GradientHexToRgb { hex } => json!(zen_core::gradient::hex_to_rgb(&hex)?),
        Request::GradientInitialPosition { rgb } => {
            json!(zen_core::gradient::calculate_initial_position(rgb))
        }
        Request::GradientPrimaryColorIndex { is_primary } => {
            json!(zen_core::gradient::primary_color_index(&is_primary))
        }
        Request::GradientInterpolateWavePath { progress } => {
            json!(zen_core::gradient::interpolate_wave_path(progress))
        }
        Request::LearnerRecord { inputs, input, now } => {
            json!(zen_core::urlbar::learner_record(&inputs, &input, now))
        }
        Request::LearnerRank { inputs, query, now } => {
            json!(zen_core::urlbar::learner_rank(&inputs, &query, now))
        }
        Request::SiteSearchById { id } => {
            json!(site_search_sites().into_iter().find(|site| site.id == id))
        }
        Request::SiteSearchMatch {
            typed,
            value,
            engines,
        } => json!(zen_core::urlbar::match_site_search(
            &typed,
            &value,
            &site_search_sites(),
            &engines
        )),
        Request::SiteSearchUrl { search_url, query } => {
            json!(zen_core::urlbar::site_search_url(&search_url, &query)?)
        }
        Request::KbsNormalizeModifiers { names, platform } => {
            json!(zen_core::kbs::normalize_modifiers(&names, &platform))
        }
        Request::KbsBindingFrom {
            names,
            key,
            keycode,
            platform,
        } => json!(zen_core::kbs::binding_from(
            &names,
            key.as_deref(),
            keycode.as_deref(),
            &platform
        )),
        Request::KbsSameBinding { a, b, platform } => {
            json!(zen_core::kbs::same_binding(&a, &b, &platform))
        }
        Request::KbsDefaultConflict { id } => json!(zen_core::kbs::default_conflict(&id)),
        Request::KbsDefaultConflicts => json!(zen_core::kbs::default_conflicts()),
        Request::BoostIsValidDomain { domain } => {
            json!(zen_core::boosts::is_valid_shared_domain(&domain))
        }
        Request::BoostSanitizeCss { css } => json!(zen_core::boosts::sanitize_shared_css(&css)),
        Request::BoostIsSafeSelector { selector } => {
            json!(zen_core::boosts::is_safe_selector(&selector))
        }
        Request::BoostSanitizeFilename { name } => {
            json!(zen_core::boosts::sanitize_export_filename(&name))
        }
        Request::BoostEmptyData => zen_core::boosts::empty_boost_data(),
        Request::BoostFromShared { data, name } => {
            zen_core::boosts::boost_data_from_shared(&data, name.as_deref())
        }
        Request::ShareParseUrl { spec, base_url } => {
            json!(zen_core::share::parse_share_url(&spec, &base_url))
        }
        Request::ShareValidateDoc { doc } => json!(zen_core::share::validate_share_document(&doc)),
        Request::ShareHashDoc { doc, name } => {
            json!(zen_core::share::hash_share_document(&doc, name.as_deref()))
        }
        Request::SharePruneCache { entries, now_ms } => {
            json!(zen_core::share::prune_share_cache(&entries, now_ms))
        }
        Request::ShareHttpErrorCode { status } => json!(zen_core::share::http_error_code(status)),
        Request::ShareIsShareableUrl { url } => json!(zen_core::share::is_shareable_url(&url)),
        Request::ShareIsShareableIcon { icon } => json!(zen_core::share::is_shareable_icon(&icon)),
        Request::ShareIsFolderIcon { icon } => json!(zen_core::share::is_folder_icon(&icon)),
        Request::ShareSerializeIcon { icon } => {
            json!(zen_core::share::serialize_share_icon(icon.as_deref()))
        }
        Request::ShareParseCssColor { value } => json!(zen_core::share::parse_css_color(&value)),
        Request::ShareSerializeTheme { theme } => json!(zen_core::share::serialize_theme(&theme)),
        Request::ShareCreateErrorDesc { code } => {
            json!(zen_core::share::create_error_description(code.as_deref()))
        }
        Request::ShareImportErrorDesc { code } => {
            json!(zen_core::share::import_error_description(code.as_deref()))
        }
        Request::SyncIconUrl { icon } => json!(zen_core::sync::syncable_icon_url(icon.as_deref())),
        Request::SyncCanonicalJson { raw_json } => {
            let value: Value =
                serde_json::from_str(&raw_json).map_err(|_| "invalid canonical JSON input")?;
            json!(zen_core::sync::canonical_json_str(&value))
        }
        Request::SyncRecordDigest {
            kind,
            raw_data_json,
        } => {
            let value: Value =
                serde_json::from_str(&raw_data_json).map_err(|_| "invalid sync record JSON")?;
            json!(zen_core::sync::record_digest(&kind, &value))
        }
        Request::SyncDiff {
            uploaded,
            current,
            pending,
            applied_at_stamp,
        } => json!(zen_core::sync::compute_changed_ids(
            &uploaded,
            &current,
            &pending,
            &applied_at_stamp
        )),
        Request::SyncBuiltinId { guid } => {
            json!(zen_core::sync::builtin_id_for_guid(guid.as_deref()))
        }
        Request::SyncTabMaterial { tab } => json!(tab.is_tab_record_material()),
        Request::SyncTabSyncable {
            tab,
            sync_normal_tabs,
        } => json!(tab.is_syncable(sync_normal_tabs)),
        Request::SyncTabIdentity { input } => json!(zen_core::sync::resolve_tab_identity(&input)),
        Request::SyncChildSequence { input } => json!(zen_core::sync::child_sequence(&input)),
        Request::ActionFuzzyScore { target, query } => {
            json!(zen_core::urlbar::calculate_fuzzy_score(&target, &query))
        }
        Request::ActionScore {
            target,
            query,
            is_prefixed,
        } => json!(zen_core::urlbar::score_action_match(
            &target,
            &query,
            is_prefixed
        )),
        Request::ModSanitizeName { name } => {
            json!(zen_core::mods::sanitize_mod_name(name.as_deref()))
        }
        Request::ModSanitizeProp { property } => {
            json!(zen_core::mods::sanitize_pref_property(property.as_deref()))
        }
        Request::ModCompareVersions { v1, v2 } => {
            json!(zen_core::mods::compare_versions(&v1, &v2))
        }
        Request::ModApiUrl { mod_id } => json!(zen_core::mods::compose_mod_api_url(&mod_id)),
        Request::ModValidateAssetUrl { url } => {
            match zen_core::mods::validate_mod_asset_url(&url) {
                Ok(()) => json!("ok"),
                Err(reason) => json!(reason),
            }
        }
        Request::ModFilterPreferences {
            preferences,
            current_os,
        } => json!(zen_core::mods::filter_mod_preferences(
            &preferences,
            &current_os
        )),
        Request::ModBuildStylesheet { timestamp, mods } => {
            json!(zen_core::mods::build_mods_stylesheet(&timestamp, &mods))
        }
        Request::RssValidRoot { local_name } => {
            json!(zen_core::live_folders::is_valid_rss_root(
                local_name.as_deref()
            ))
        }
        Request::RssIsHttpUrl { url } => json!(zen_core::live_folders::is_http_or_https_url(&url)),
        Request::RssFilterItems {
            items,
            time_range,
            cutoff_time,
            max_items,
        } => json!(zen_core::live_folders::filter_rss_items(
            &items,
            time_range,
            cutoff_time,
            max_items
        )),
        Request::RssOptions {
            max_items,
            time_range,
        } => zen_core::live_folders::rss_options(max_items, time_range),
        Request::GithubBuildQueries { input } => {
            json!(zen_core::live_folders::github_build_queries(&input))
        }
        Request::GithubOptions { input } => zen_core::live_folders::github_options(&input),
        Request::GithubParseIssuePath { pathname } => {
            json!(zen_core::live_folders::github_parse_issue_path(&pathname))
        }
        Request::MigrationParseArcSidebar { sidebar } => {
            zen_core::migration::parse_arc_sidebar(&sidebar)
        }
        Request::MigrationFilterArcPlan { plan, profile_id } => {
            zen_core::migration::filter_arc_plan(&plan, &profile_id)
        }
        Request::MigrationSpaceThemeFromArc { theme, is_macos } => {
            zen_core::migration::space_theme_from_arc(&theme, is_macos)
        }
        Request::MigrationBookmarkTreeToItems {
            children,
            type_folder,
            type_bookmark,
        } => zen_core::migration::bookmark_tree_to_items(&children, type_folder, type_bookmark),
        Request::GoogleSapisidAuth {
            ts_ms,
            origin,
            sapisid,
            sapisid_1p,
            sapisid_3p,
        } => json!(zen_core::integrations::google_sapisid_auth(
            ts_ms,
            &origin,
            sapisid.as_deref(),
            sapisid_1p.as_deref(),
            sapisid_3p.as_deref()
        )),
        Request::GoogleCalendarUsableKey { key } => {
            json!(zen_core::integrations::google_calendar_usable_key(&key))
        }
        Request::GoogleCalendarSelectCalendars {
            items,
            fallback_email,
        } => json!(zen_core::integrations::google_calendar_select_calendars(
            &items,
            fallback_email.as_deref()
        )),
        Request::GoogleCalendarMergeEvents {
            lists,
            now_ms,
            end_ms,
        } => json!(zen_core::integrations::google_calendar_merge_events(
            &lists, now_ms, end_ms
        )),
        Request::CalendarIsWebUrl { url } => {
            json!(zen_core::integrations::calendar_is_web_url(&url))
        }
        Request::CalendarFindAccountEmail { html } => {
            json!(zen_core::integrations::calendar_find_account_email(&html))
        }
        Request::CalendarParseEvents {
            payload,
            local_times,
        } => json!(zen_core::integrations::calendar_parse_events(
            &payload,
            &local_times
        )),
        Request::GoogleIntegrationScope {
            app,
            file_path,
            query,
        } => json!(zen_core::integrations::google_integration_scope(
            &app, &file_path, &query
        )),
        Request::GmailMessageId { href } => {
            json!(zen_core::integrations::gmail_message_id_of(&href))
        }
        Request::GmailParseInboxFeed { xml } => {
            json!(zen_core::integrations::gmail_parse_inbox_feed(&xml))
        }
        Request::GithubParsePullUrl { file_path } => {
            json!(zen_core::integrations::github_parse_pull_url(&file_path))
        }
        Request::GithubAuthorName { login } => {
            json!(zen_core::integrations::github_author_name(login.as_deref()))
        }
        Request::GithubPullItem { pr } => zen_core::integrations::github_pull_item(&pr),
        Request::FigmaParseRecentFiles { json } => {
            json!(zen_core::integrations::figma_parse_recent_files(&json))
        }
        Request::NotionWorkspacesOf { json } => {
            json!(zen_core::integrations::notion_workspaces_of(&json))
        }
        Request::NotionParseRecentPages { json } => {
            json!(zen_core::integrations::notion_parse_recent_pages(&json))
        }
        Request::NotionItemUrl { origin, id, title } => {
            json!(zen_core::integrations::notion_item_url(
                &origin,
                id.as_deref(),
                title.as_deref()
            ))
        }
        Request::LibraryExtensionOf { file_name } => {
            json!(zen_core::library::extension_of(file_name.as_deref()))
        }
        Request::LibraryMediaKindOf {
            content_type,
            extension,
        } => json!(zen_core::library::media_kind_of(&content_type, &extension)),
        Request::LibraryFileGroupOf {
            content_type,
            extension,
        } => json!(zen_core::library::file_group_of(&content_type, &extension)),
        Request::LibraryCanDrawThumbnail { content_type } => {
            json!(zen_core::library::can_draw_thumbnail(&content_type))
        }
        Request::LibraryBlockedL10nId {
            verdict,
            uncommon,
            insecure,
            unwanted,
        } => json!(zen_core::library::download_blocked_l10n_id(
            verdict.as_deref(),
            &uncommon,
            &insecure,
            &unwanted
        )),
        Request::LibraryCanRetryDownload {
            stopped,
            succeeded,
            blocked,
            canceled,
            has_error,
        } => json!(zen_core::library::can_retry_download(
            stopped, succeeded, blocked, canceled, has_error
        )),
        Request::LibraryFormatTransferText {
            current,
            current_unit,
            total_value,
            total_unit,
            has_progress,
            rate,
            time_left,
        } => {
            let total = match (total_value.as_deref(), total_unit.as_deref()) {
                (Some(v), Some(u)) => Some((v, u)),
                _ => None,
            };
            json!(zen_core::library::format_transfer_text(
                &current,
                &current_unit,
                total,
                has_progress,
                &rate,
                &time_left
            ))
        }
        Request::LittleWindowSize {
            stored_width,
            stored_height,
            avail_width,
            avail_height,
        } => json!(zen_core::little_window::little_window_size(
            stored_width.as_deref(),
            stored_height.as_deref(),
            avail_width,
            avail_height
        )),
        Request::LittleWindowPosition { input } => {
            json!(zen_core::little_window::little_window_position(&input))
        }
        Request::LittleWindowFeatures {
            width,
            height,
            position,
        } => json!(zen_core::little_window::little_window_features(
            width,
            height,
            position.as_ref()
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
