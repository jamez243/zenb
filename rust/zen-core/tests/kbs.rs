// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use zen_core::kbs::{
    CONFLICT_ASK, CONFLICT_WEBSITE, CONFLICT_ZEN, binding_from, default_conflict,
    default_conflicts, normalize_modifiers, same_binding,
};

#[test]
fn normalizes_modifiers_per_platform() {
    let raw = ["Shift", "ctrl", "Meta", "alt"]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(
        normalize_modifiers(&raw, "macosx"),
        "accel,alt,control,shift"
    );
    assert_eq!(normalize_modifiers(&raw, "linux"), "accel,alt,meta,shift");
    assert_eq!(normalize_modifiers(&raw, "win"), "accel,alt,shift");
}

#[test]
fn builds_and_compares_bindings() {
    let a = binding_from(&["Ctrl".into(), "shift".into()], Some("k"), None, "linux");
    let b = binding_from(&["shift".into(), "accel".into()], Some("K"), None, "linux");
    assert_eq!(a.modifiers.as_deref(), Some("accel,shift"));
    assert_eq!(a.key.as_deref(), Some("K"));
    assert!(same_binding(&a, &b, "linux"));

    let kc = binding_from(&["meta".into()], Some("x"), Some("vk_escape"), "macosx");
    assert_eq!(kc.modifiers.as_deref(), Some("accel"));
    assert_eq!(kc.keycode.as_deref(), Some("VK_ESCAPE"));
    assert_eq!(kc.key, None);
    assert!(!same_binding(&a, &kc, "macosx"));
}

#[test]
fn default_conflict_table_matches_upstream_counts() {
    let table = default_conflicts();
    assert_eq!(table.iter().filter(|(_, v)| *v == CONFLICT_ZEN).count(), 17);
    assert_eq!(
        table.iter().filter(|(_, v)| *v == CONFLICT_WEBSITE).count(),
        34
    );
    assert_eq!(default_conflict("zen-copy-url"), CONFLICT_ZEN);
    assert_eq!(default_conflict("key_find"), CONFLICT_WEBSITE);
    assert_eq!(default_conflict("some-unknown-key"), CONFLICT_ASK);
}
