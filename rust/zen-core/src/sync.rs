// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Spaces Sync icon normalization, canonical JSON, record digests, and
//! outgoing diff calculation from `src/zen/sync/ZenSpacesSyncModel.sys.mjs`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::crypto;

const LOCAL_ICON_PROTOCOLS: &[&str] = &["data:", "chrome:", "about:", "resource:"];

fn decode_form_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &bytes[i + 1..i + 3];
                if let (Some(hi), Some(lo)) = (hex_val(hex[0]), hex_val(hex[1])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn extract_query_param(url: &str, name: &str) -> Option<String> {
    let after_q = url.split_once('?')?.1;
    let query = after_q.split('#').next().unwrap_or(after_q);
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k_raw, v_raw) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_form_component(k_raw) == name {
            return Some(decode_form_component(v_raw));
        }
    }
    None
}

/// Normalizes a tab icon URL for Spaces Sync, unwrapping `moz-remote-image:`.
pub fn syncable_icon_url(icon: Option<&str>) -> String {
    let Some(raw) = icon else {
        return String::new();
    };
    if raw.is_empty() {
        return String::new();
    }
    let resolved = if raw.starts_with("moz-remote-image:") {
        match extract_query_param(raw, "url") {
            Some(url) if !url.is_empty() => url,
            _ => return String::new(),
        }
    } else {
        raw.to_owned()
    };
    if LOCAL_ICON_PROTOCOLS
        .iter()
        .any(|prefix| resolved.starts_with(prefix))
    {
        resolved
    } else {
        String::new()
    }
}

pub fn canonical_json_str(value: &Value) -> String {
    crypto::canonical_json(value)
}

/// Base64 SHA-256 digest of `canonicalJSON({ kind, data })`.
pub fn record_digest(kind: &str, data: &Value) -> String {
    let envelope = json!({
        "kind": kind,
        "data": data,
    });
    let canonical = crypto::canonical_json(&envelope);
    crypto::base64_standard(&crypto::sha256(canonical.as_bytes()))
}

/// Computes IDs that differ from `uploaded`, skipping `pending` deletions and
/// IDs applied in the current projection skew window (`applied_at_stamp`).
pub fn compute_changed_ids(
    uploaded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    pending: &[String],
    applied_at_stamp: &[String],
) -> Vec<String> {
    let pending_set: BTreeSet<&str> = pending.iter().map(String::as_str).collect();
    let applied_set: BTreeSet<&str> = applied_at_stamp.iter().map(String::as_str).collect();

    let mut changed = Vec::new();
    for (id, digest) in current {
        if uploaded.get(id) != Some(digest) && !applied_set.contains(id.as_str()) {
            changed.push(id.clone());
        }
    }
    for id in uploaded.keys() {
        if !current.contains_key(id)
            && !pending_set.contains(id.as_str())
            && !applied_set.contains(id.as_str())
        {
            changed.push(id.clone());
        }
    }
    changed
}

pub fn has_pending_changes(
    uploaded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    pending: &[String],
    applied_at_stamp: &[String],
) -> bool {
    !compute_changed_ids(uploaded, current, pending, applied_at_stamp).is_empty()
}

/// Maps `"builtin-1"`..`"builtin-4"` to their numeric built-in container ID.
pub fn builtin_id_for_guid(guid: Option<&str>) -> Option<u32> {
    let suffix = guid?.strip_prefix("builtin-")?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = suffix.parse::<u32>().ok()?;
    (1..=4).contains(&id).then_some(id)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabMaterialInput {
    #[serde(default)]
    pub has_sync_id: bool,
    #[serde(default)]
    pub is_empty: bool,
    #[serde(default)]
    pub is_glance: bool,
    #[serde(default)]
    pub has_live_folder_item_id: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub essential: bool,
}

impl TabMaterialInput {
    pub fn is_tab_record_material(&self) -> bool {
        self.has_sync_id && !self.is_empty && !self.is_glance && !self.has_live_folder_item_id
    }

    pub fn is_syncable(&self, sync_normal_tabs: bool) -> bool {
        self.is_tab_record_material() && (self.pinned || self.essential || sync_normal_tabs)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabEntryInput {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabIdentityInput {
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub essential: bool,
    #[serde(default)]
    pub initial_url: Option<String>,
    #[serde(default)]
    pub initial_title: Option<String>,
    #[serde(default)]
    pub initial_image: Option<String>,
    #[serde(default)]
    pub entries: Vec<TabEntryInput>,
    #[serde(default)]
    pub index: Option<i64>,
    #[serde(default)]
    pub has_static_icon: bool,
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TabIdentity {
    pub url: String,
    pub title: String,
    pub icon: String,
}

/// Resolves a synced tab's canonical `{ url, title, icon }` identity.
pub fn resolve_tab_identity(input: &TabIdentityInput) -> Option<TabIdentity> {
    let use_initial = input.pinned || input.essential;
    let mut url = if use_initial {
        input.initial_url.as_deref()
    } else {
        None
    };
    let mut title = if use_initial {
        input.initial_title.as_deref()
    } else {
        None
    };
    if matches!(url, None | Some("") | Some("about:blank")) && !input.entries.is_empty() {
        let len = input.entries.len() as i64;
        let raw_idx = input
            .index
            .filter(|&i| i != 0)
            .unwrap_or(len)
            .saturating_sub(1);
        let idx = raw_idx.clamp(0, len - 1) as usize;
        let entry = &input.entries[idx];
        if let Some(entry_url) = entry.url.as_deref()
            && !entry_url.is_empty()
            && entry_url != "about:blank"
        {
            url = Some(entry_url);
            if title.is_none() {
                title = entry.title.as_deref();
            }
        }
    }
    let resolved_url = url?;
    if resolved_url.is_empty() || resolved_url == "about:blank" {
        return None;
    }
    let raw_icon = if input.has_static_icon {
        input.image.as_deref()
    } else if use_initial {
        input
            .initial_image
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(input.image.as_deref())
    } else {
        input.image.as_deref()
    };
    Some(TabIdentity {
        url: resolved_url.to_owned(),
        title: title.unwrap_or("").to_owned(),
        icon: syncable_icon_url(raw_icon),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSequenceTab {
    #[serde(default)]
    pub zen_sync_id: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub zen_essential: bool,
    #[serde(default)]
    pub zen_workspace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSequenceFolder {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSequenceScope {
    #[serde(default)]
    pub space: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSequenceInput {
    #[serde(default)]
    pub all_tabs: Vec<ChildSequenceTab>,
    #[serde(default)]
    pub syncable_tab_ids: Vec<String>,
    #[serde(default)]
    pub split_ids: Vec<String>,
    #[serde(default)]
    pub split_parents: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub split_ws: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub folders: Vec<ChildSequenceFolder>,
    pub scope: ChildSequenceScope,
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|s| !s.is_empty())
}

fn scope_child_folder<'a>(
    folder_by_id: &BTreeMap<&'a str, &'a ChildSequenceFolder>,
    scope: &ChildSequenceScope,
    folder_id: &'a str,
) -> Option<&'a str> {
    let scope_folder = non_empty(scope.folder.as_deref());
    let scope_space = non_empty(scope.space.as_deref());
    let mut seen = BTreeSet::new();
    let mut current = folder_by_id.get(folder_id).copied();
    while let Some(folder) = current {
        if !seen.insert(folder.id.as_str()) {
            break;
        }
        let parent_id = non_empty(folder.parent_id.as_deref());
        let is_direct = match scope_folder {
            Some(target) => parent_id == Some(target),
            None => parent_id.is_none(),
        };
        if is_direct {
            if let Some(target_space) = scope_space
                && non_empty(folder.workspace_id.as_deref()) != Some(target_space)
            {
                return None;
            }
            return Some(folder.id.as_str());
        }
        current = parent_id.and_then(|pid| folder_by_id.get(pid).copied());
    }
    None
}

/// Builds the ordered child ID list for a space's pinned section or a folder.
pub fn child_sequence(input: &ChildSequenceInput) -> Vec<String> {
    let syncable_tab_ids: BTreeSet<&str> =
        input.syncable_tab_ids.iter().map(String::as_str).collect();
    let split_ids: BTreeSet<&str> = input.split_ids.iter().map(String::as_str).collect();
    let folder_by_id: BTreeMap<&str, &ChildSequenceFolder> = input
        .folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect();
    let scope_space = non_empty(input.scope.space.as_deref());
    let scope_folder = non_empty(input.scope.folder.as_deref());

    let mut seq = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |id: &str| {
        if seen.insert(id.to_owned()) {
            seq.push(id.to_owned());
        }
    };

    for tab in &input.all_tabs {
        let group_id = non_empty(tab.group_id.as_deref());
        let Some(group_id) = group_id else {
            if let (Some(target_space), Some(sync_id)) =
                (scope_space, non_empty(tab.zen_sync_id.as_deref()))
                && !tab.zen_essential
                && non_empty(tab.zen_workspace.as_deref()) == Some(target_space)
                && syncable_tab_ids.contains(sync_id)
            {
                push(sync_id);
            }
            continue;
        };
        if scope_folder == Some(group_id) {
            if let Some(sync_id) = non_empty(tab.zen_sync_id.as_deref())
                && syncable_tab_ids.contains(sync_id)
            {
                push(sync_id);
            }
            continue;
        }
        if split_ids.contains(group_id) || input.split_parents.contains_key(group_id) {
            let parent = input
                .split_parents
                .get(group_id)
                .and_then(|v| non_empty(v.as_deref()));
            let is_direct = match scope_folder {
                Some(target) => parent == Some(target),
                None => parent.is_none(),
            };
            if is_direct {
                if split_ids.contains(group_id)
                    && scope_space.is_none_or(|target_space| {
                        input
                            .split_ws
                            .get(group_id)
                            .and_then(|v| non_empty(v.as_deref()))
                            == Some(target_space)
                    })
                {
                    push(group_id);
                }
            } else if let Some(parent_id) = parent
                && let Some(child) = scope_child_folder(&folder_by_id, &input.scope, parent_id)
            {
                push(child);
            }
            continue;
        }
        if folder_by_id.contains_key(group_id)
            && let Some(child) = scope_child_folder(&folder_by_id, &input.scope, group_id)
        {
            push(child);
        }
    }

    seq
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn resolves_builtins_tab_material_identity_and_child_sequence() {
        assert_eq!(builtin_id_for_guid(Some("builtin-1")), Some(1));
        assert_eq!(builtin_id_for_guid(Some("builtin-4")), Some(4));
        assert_eq!(builtin_id_for_guid(Some("builtin-0")), None);
        assert_eq!(builtin_id_for_guid(Some("builtin-5")), None);
        assert_eq!(builtin_id_for_guid(Some("builtin-1.0")), None);
        assert_eq!(builtin_id_for_guid(Some("builtin- 1")), None);
        assert_eq!(builtin_id_for_guid(Some("custom-guid")), None);

        let normal = TabMaterialInput {
            has_sync_id: true,
            is_empty: false,
            is_glance: false,
            has_live_folder_item_id: false,
            pinned: false,
            essential: false,
        };
        assert!(normal.is_tab_record_material());
        assert!(!normal.is_syncable(false));
        assert!(normal.is_syncable(true));

        let pinned_identity = resolve_tab_identity(&TabIdentityInput {
            pinned: true,
            essential: false,
            initial_url: Some("https://pin.example".to_owned()),
            initial_title: Some("Pin".to_owned()),
            initial_image: Some("chrome://pin.svg".to_owned()),
            entries: vec![TabEntryInput {
                url: Some("https://live.example".to_owned()),
                title: Some("Live".to_owned()),
            }],
            index: Some(1),
            has_static_icon: false,
            image: Some("https://remote.example/icon.png".to_owned()),
        })
        .unwrap();
        assert_eq!(pinned_identity.url, "https://pin.example");
        assert_eq!(pinned_identity.icon, "chrome://pin.svg");

        let blank_fallback = resolve_tab_identity(&TabIdentityInput {
            pinned: true,
            essential: false,
            initial_url: Some("about:blank".to_owned()),
            initial_title: None,
            initial_image: None,
            entries: vec![TabEntryInput {
                url: Some("https://live.example".to_owned()),
                title: Some("Live".to_owned()),
            }],
            index: Some(1),
            has_static_icon: true,
            image: Some("data:image/svg+xml,<svg/>".to_owned()),
        })
        .unwrap();
        assert_eq!(blank_fallback.url, "https://live.example");
        assert_eq!(blank_fallback.title, "Live");
        assert_eq!(blank_fallback.icon, "data:image/svg+xml,<svg/>");

        let seq_input = ChildSequenceInput {
            all_tabs: vec![
                ChildSequenceTab {
                    zen_sync_id: Some("t1".to_owned()),
                    group_id: None,
                    zen_essential: false,
                    zen_workspace: Some("ws1".to_owned()),
                },
                ChildSequenceTab {
                    zen_sync_id: Some("t2".to_owned()),
                    group_id: Some("f-nested".to_owned()),
                    zen_essential: false,
                    zen_workspace: Some("ws1".to_owned()),
                },
                ChildSequenceTab {
                    zen_sync_id: Some("t3".to_owned()),
                    group_id: Some("split-1".to_owned()),
                    zen_essential: false,
                    zen_workspace: Some("ws1".to_owned()),
                },
                ChildSequenceTab {
                    zen_sync_id: Some("t4".to_owned()),
                    group_id: Some("f-cycle-a".to_owned()),
                    zen_essential: false,
                    zen_workspace: Some("ws1".to_owned()),
                },
            ],
            syncable_tab_ids: vec![
                "t1".to_owned(),
                "t2".to_owned(),
                "t3".to_owned(),
                "t4".to_owned(),
            ],
            split_ids: vec!["split-1".to_owned()],
            split_parents: BTreeMap::from([("split-1".to_owned(), None)]),
            split_ws: BTreeMap::from([("split-1".to_owned(), Some("ws1".to_owned()))]),
            folders: vec![
                ChildSequenceFolder {
                    id: "f-root".to_owned(),
                    parent_id: None,
                    workspace_id: Some("ws1".to_owned()),
                },
                ChildSequenceFolder {
                    id: "f-nested".to_owned(),
                    parent_id: Some("f-root".to_owned()),
                    workspace_id: Some("ws1".to_owned()),
                },
                ChildSequenceFolder {
                    id: "f-cycle-a".to_owned(),
                    parent_id: Some("f-cycle-b".to_owned()),
                    workspace_id: Some("ws1".to_owned()),
                },
                ChildSequenceFolder {
                    id: "f-cycle-b".to_owned(),
                    parent_id: Some("f-cycle-a".to_owned()),
                    workspace_id: Some("ws1".to_owned()),
                },
            ],
            scope: ChildSequenceScope {
                space: Some("ws1".to_owned()),
                folder: None,
            },
        };
        assert_eq!(child_sequence(&seq_input), vec!["t1", "f-root", "split-1"]);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingBatchRecord {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub has_data: bool,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifiedBatch {
    pub containers: Vec<usize>,
    pub spaces: Vec<usize>,
    pub tabs: Vec<usize>,
    pub folders: Vec<usize>,
    pub splits: Vec<usize>,
    pub layout: Option<usize>,
    pub deleted: Vec<usize>,
    pub handled: Vec<usize>,
}

/// Classifies incoming Spaces Sync records into typed index buckets.
pub fn classify_incoming_batch(
    records: &[IncomingBatchRecord],
    sync_normal_tabs: bool,
) -> ClassifiedBatch {
    let mut out = ClassifiedBatch::default();
    for (idx, record) in records.iter().enumerate() {
        let Some(id) = record.id.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        if record.deleted {
            if id != "layout" {
                out.deleted.push(idx);
            }
            out.handled.push(idx);
            continue;
        }
        if !record.has_data {
            continue;
        }
        if record.pinned == Some(false) && !sync_normal_tabs {
            continue;
        }
        match record.kind.as_deref() {
            Some("container") => out.containers.push(idx),
            Some("space") => out.spaces.push(idx),
            Some("tab") => out.tabs.push(idx),
            Some("folder") => out.folders.push(idx),
            Some("split") => out.splits.push(idx),
            Some("layout") => out.layout = Some(idx),
            _ => continue,
        }
        out.handled.push(idx);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderParentEdge {
    pub key: String,
    #[serde(default)]
    pub parent_folder_id: Option<String>,
}

/// Orders folder indices parents-first, guarding against corrupt parent cycles.
pub fn order_folders_parents_first(folders: &[FolderParentEdge]) -> Vec<usize> {
    let parents: BTreeMap<&str, Option<&str>> = folders
        .iter()
        .map(|f| (f.key.as_str(), non_empty(f.parent_folder_id.as_deref())))
        .collect();
    let depth_of = |key: &str| {
        let mut seen = BTreeSet::new();
        seen.insert(key);
        let mut depth = 0usize;
        let mut parent = parents.get(key).copied().flatten();
        while let Some(pid) = parent {
            if !parents.contains_key(pid) || !seen.insert(pid) {
                break;
            }
            depth += 1;
            parent = parents.get(pid).copied().flatten();
        }
        depth
    };
    let mut indices: Vec<usize> = (0..folders.len()).collect();
    indices.sort_by_key(|&i| depth_of(folders[i].key.as_str()));
    indices
}

/// Mirrors the skip/retarget decision in `ZenSpacesSyncApplier.#retargetUnloadedTab`.
pub fn should_retarget_unloaded_tab(
    entries: &[TabEntryInput],
    index: Option<i64>,
    target_url: &str,
    target_title: &str,
    previous_pin_url: Option<&str>,
) -> bool {
    let mut current_url: Option<&str> = None;
    let mut current_title = "";
    if !entries.is_empty() {
        let len = entries.len() as i64;
        let idx = (index.filter(|&i| i != 0).unwrap_or(len) - 1).clamp(0, len - 1) as usize;
        current_url = non_empty(entries[idx].url.as_deref());
        current_title = entries[idx].title.as_deref().unwrap_or("");
    }
    let prev = non_empty(previous_pin_url);
    if current_url == Some(target_url) && current_title == target_title {
        return false;
    }
    if let (Some(curr), Some(prev_url)) = (current_url, prev)
        && curr != target_url
        && curr != prev_url
    {
        return false;
    }
    true
}

/// Merges a layout record's space order with existing local spaces.
/// Returns `Some(indices)` only when the resulting order differs and preserves count.
pub fn merge_space_order(current_uuids: &[String], layout_uuids: &[String]) -> Option<Vec<usize>> {
    if layout_uuids.len() <= 1 {
        return None;
    }
    let by_uuid: BTreeMap<&str, usize> = current_uuids
        .iter()
        .enumerate()
        .map(|(i, uuid)| (uuid.as_str(), i))
        .collect();
    let layout_set: BTreeSet<&str> = layout_uuids.iter().map(String::as_str).collect();
    let mut ordered: Vec<usize> = layout_uuids
        .iter()
        .filter_map(|uuid| by_uuid.get(uuid.as_str()).copied())
        .collect();
    for (idx, uuid) in current_uuids.iter().enumerate() {
        if !layout_set.contains(uuid.as_str()) {
            ordered.push(idx);
        }
    }
    if ordered.len() != current_uuids.len() {
        return None;
    }
    let changed = ordered
        .iter()
        .enumerate()
        .any(|(i, &orig_idx)| current_uuids[i] != current_uuids[orig_idx]);
    changed.then_some(ordered)
}

#[cfg(test)]
mod applier_tests {
    use super::*;

    #[test]
    fn classifies_batches_respects_normal_tabs_and_layout_tombstones() {
        let records = vec![
            IncomingBatchRecord::default(),
            IncomingBatchRecord {
                id: Some("layout".to_owned()),
                deleted: true,
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("t-del".to_owned()),
                deleted: true,
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("no-data".to_owned()),
                kind: Some("tab".to_owned()),
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("normal".to_owned()),
                has_data: true,
                pinned: Some(false),
                kind: Some("tab".to_owned()),
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("future".to_owned()),
                has_data: true,
                kind: Some("widget".to_owned()),
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("sp1".to_owned()),
                has_data: true,
                kind: Some("space".to_owned()),
                ..Default::default()
            },
            IncomingBatchRecord {
                id: Some("layout".to_owned()),
                has_data: true,
                kind: Some("layout".to_owned()),
                ..Default::default()
            },
        ];
        let off = classify_incoming_batch(&records, false);
        assert_eq!(off.deleted, vec![2]);
        assert_eq!(off.tabs, Vec::<usize>::new());
        assert_eq!(off.spaces, vec![6]);
        assert_eq!(off.layout, Some(7));
        assert_eq!(off.handled, vec![1, 2, 6, 7]);

        let on = classify_incoming_batch(&records, true);
        assert_eq!(on.tabs, vec![4]);
        assert_eq!(on.handled, vec![1, 2, 4, 6, 7]);
    }

    #[test]
    fn orders_folders_checks_retarget_and_merges_space_order() {
        let folders = vec![
            FolderParentEdge {
                key: "child".to_owned(),
                parent_folder_id: Some("mid".to_owned()),
            },
            FolderParentEdge {
                key: "root".to_owned(),
                parent_folder_id: None,
            },
            FolderParentEdge {
                key: "mid".to_owned(),
                parent_folder_id: Some("root".to_owned()),
            },
            FolderParentEdge {
                key: "cyc-a".to_owned(),
                parent_folder_id: Some("cyc-b".to_owned()),
            },
            FolderParentEdge {
                key: "cyc-b".to_owned(),
                parent_folder_id: Some("cyc-a".to_owned()),
            },
        ];
        let ordered = order_folders_parents_first(&folders);
        let pos = |k: &str| ordered.iter().position(|&i| folders[i].key == k).unwrap();
        assert!(pos("root") < pos("mid"));
        assert!(pos("mid") < pos("child"));
        assert_eq!(ordered.len(), 5);

        let entries = vec![TabEntryInput {
            url: Some("https://a.test".to_owned()),
            title: Some("Title A".to_owned()),
        }];
        assert!(!should_retarget_unloaded_tab(
            &entries,
            Some(1),
            "https://a.test",
            "Title A",
            None
        ));
        assert!(should_retarget_unloaded_tab(
            &entries,
            Some(1),
            "https://a.test",
            "Title B",
            None
        ));
        assert!(!should_retarget_unloaded_tab(
            &entries,
            Some(1),
            "https://new.test",
            "New",
            Some("https://old-pin.test")
        ));
        assert!(should_retarget_unloaded_tab(
            &entries,
            Some(1),
            "https://new.test",
            "New",
            Some("https://a.test")
        ));

        let current = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(merge_space_order(&current, &["b".to_owned()]), None);
        assert_eq!(
            merge_space_order(&current, &["a".to_owned(), "b".to_owned()]),
            None
        );
        assert_eq!(
            merge_space_order(&current, &["c".to_owned(), "a".to_owned()]),
            Some(vec![2, 0, 1])
        );
        assert_eq!(
            merge_space_order(&current, &["a".to_owned(), "a".to_owned(), "b".to_owned()]),
            None
        );
    }
}
