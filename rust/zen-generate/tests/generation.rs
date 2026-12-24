// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("zen-generate-{name}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_surfer_and_prefs(root: &Path) {
    fs::write(
        root.join("surfer.json"),
        r#"{
  "appId": "zen",
  "binaryName": "zen",
  "updateHostname": "updates.zen-browser.app",
  "version": { "product": "firefox", "version": "162.0.2", "candidate": "162.0.2", "candidateBuild": 1 },
  "brands": {
    "release": { "release": { "displayVersion": "1.28b", "github": { "repo": "zen-browser/desktop" } } },
    "twilight": { "release": { "displayVersion": "1.29t", "github": { "repo": "zen-browser/desktop" } } }
  }
}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("prefs/zen")).unwrap();
    fs::write(
        root.join("prefs/zen/sample.yaml"),
        "- name: zen.alpha\n  value: true\n- name: zen.floor\n  value: 15\n  cpptype: uint32_t\n  mirror: once\n  type: static\n",
    )
    .unwrap();
}

#[test]
fn generates_metadata_and_prefs() {
    let root = temp_dir("prefs");
    write_surfer_and_prefs(&root);
    let code = zen_generate::generate(&root).unwrap();
    assert!(code.contains("version: \"162.0.2\""));
    assert!(code.contains("name: \"zen.alpha\", value: \"true\""));
    assert!(code.contains("name: \"zen.floor\", value: \"15\""));
    assert!(zen_generate::supports(Path::new("surfer.json")));
    assert!(zen_generate::supports(Path::new("prefs/zen/sample.yaml")));
    assert!(!zen_generate::supports(Path::new("src/zen/foo.mjs")));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn parses_lazy_and_eager_update_policy_and_fails_closed() {
    let root = temp_dir("policy");
    let path = root.join(zen_generate::UPDATE_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();

    let lazy = r#"// License
const ZEN_UPDATE_PREF = "zen.updates.last-version";
const ZEN_BUILD_ID_PREF = "zen.updates.last-build-id";
const ZEN_UPDATE_SHOW = "zen.updates.show-update-notification";
const ZEN_UPDATE_NOTIFICATION_TIMEOUT_MS = 15000;
export default function checkForZenUpdates() {
  const lastVersion = Services.prefs.getStringPref(ZEN_UPDATE_PREF, "");
  Services.prefs.setStringPref(ZEN_UPDATE_PREF, version);
  if (
    version === lastVersion ||
    gZenUIManager.testingEnabled ||
    !Services.prefs.getBoolPref(ZEN_UPDATE_SHOW, true)
  ) { return; }
}
"#;
    fs::write(&path, lazy).unwrap();
    let out_lazy = zen_generate::generate_update_policy(&root).unwrap();
    assert!(out_lazy.contains("pub const ZEN_UPDATE_NOTIFICATION_TIMEOUT_MS: u64 = 15000;"));

    let eager = format!(
        "import createSidebarNotification from \"chrome://browser/content/zen-components/ZenSidebarNotification.mjs\";\n{lazy}"
    );
    fs::write(&path, eager).unwrap();
    assert_eq!(
        zen_generate::generate_update_policy(&root).unwrap(),
        out_lazy
    );

    fs::write(
        &path,
        lazy.replace("version === lastVersion", "version !== lastVersion"),
    )
    .unwrap();
    assert!(zen_generate::generate_update_policy(&root).is_err());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn generates_site_search_sites_and_rejects_invalid_entries() {
    let root = temp_dir("site-search");
    write_surfer_and_prefs(&root);
    let dump_path = root.join(zen_generate::SITE_SEARCH_PATH);
    fs::create_dir_all(dump_path.parent().unwrap()).unwrap();
    fs::write(
        &dump_path,
        r##"{
  "sites": [
    {
      "id": "youtube",
      "name": "YouTube",
      "domains": ["youtube.com"],
      "keywords": ["yt", "youtube"],
      "searchUrl": "https://www.youtube.com/results?search_query={searchTerms}",
      "color": "#ff0033"
    }
  ]
}"##,
    )
    .unwrap();
    assert!(zen_generate::supports(Path::new(
        zen_generate::SITE_SEARCH_PATH
    )));
    let code = zen_generate::generate(&root).unwrap();
    assert!(code.contains("pub static SITE_SEARCH_SITES: &[SiteSearchDef]"));
    assert!(code.contains("id: \"youtube\""));

    fs::write(
        &dump_path,
        r##"{ "sites": [{ "id": "bad", "name": "Bad", "domains": [], "keywords": [], "searchUrl": "http://example.com/?q={searchTerms}", "color": "#ff0033" }] }"##,
    )
    .unwrap();
    assert!(zen_generate::generate(&root).is_err());

    fs::write(
        &dump_path,
        r#"{ "sites": [{ "id": "bad", "name": "Bad", "domains": [], "keywords": [], "searchUrl": "https://example.com/?q={searchTerms}", "color": "red" }] }"#,
    )
    .unwrap();
    assert!(zen_generate::generate(&root).is_err());

    let _ = fs::remove_dir_all(root);
}
