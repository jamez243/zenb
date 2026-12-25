// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

const ZEN_SYNC: &str = env!("CARGO_BIN_EXE_zen-sync");

fn git(cwd: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(cwd)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn run_sync(cwd: &Path, args: &[&str]) -> Output {
    Command::new(ZEN_SYNC)
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

fn write_file(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn seed_repo(root: &Path) -> String {
    git(root, &["init", "--quiet"]);
    write_file(
        root,
        "surfer.json",
        r#"{
  "appId": "zen",
  "binaryName": "zen",
  "updateHostname": "updates.zen-browser.app",
  "version": { "product": "firefox", "version": "162.0.1", "candidate": "162.0.1", "candidateBuild": 1 },
  "brands": {
    "release": { "release": { "displayVersion": "1.28b", "github": { "repo": "zen-browser/desktop" } } },
    "twilight": { "release": { "displayVersion": "1.29t", "github": { "repo": "zen-browser/desktop" } } }
  }
}"#,
    );
    write_file(
        root,
        "prefs/zen/sample.yaml",
        "- name: zen.alpha\n  value: true\n",
    );
    write_file(
        root,
        "src/zen/tokens/base.tokens.json",
        "{\n  \"space\": {\n    \"--zen-space-2\": { \"value\": \"2px\" }\n  }\n}\n",
    );
    write_file(
        root,
        "src/zen/common/modules/ZenUpdates.mjs",
        r#"// License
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
"#,
    );
    write_file(
        root,
        "src/zen/space-routing/ZenSpaceRoutingManager.sys.mjs",
        "// v1\n",
    );
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", "v1"]);
    let rev = git(root, &["rev-parse", "HEAD"]).trim().to_owned();
    write_file(root, "rust/reviewed-revision", &format!("{rev}\n"));
    fs::create_dir_all(root.join("rust/zen-upstream/src")).unwrap();
    rev
}

#[test]
fn apply_verify_check_with_data_and_safety_guards() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed_repo(root);

    // Write matching generated token outputs for base so --with-data can verify clean tree.
    let initial_tokens = zen_tokens::generate(root).unwrap();
    write_file(root, zen_tokens::CSS_REL_PATH, &initial_tokens.css);
    write_file(root, zen_tokens::STUDIO_REL_PATH, &initial_tokens.studio);
    git(
        root,
        &[
            "add",
            "src/zen/common/styles/zen-tokens.css",
            "src/zen/tokens/tokens-studio.json",
        ],
    );
    git(root, &["commit", "--quiet", "-m", "baseline tokens"]);
    let base = git(root, &["rev-parse", "HEAD"]).trim().to_owned();
    write_file(root, "rust/reviewed-revision", &format!("{base}\n"));

    let out = run_sync(root, &["apply", "--rev", &base]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let snapshot_path = root.join("rust/zen-upstream/src/generated.rs");
    let base_snap = fs::read_to_string(&snapshot_path).unwrap();
    assert!(base_snap.contains("162.0.1"));

    let out = run_sync(root, &["verify"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Advance upstream with a mixed commit: surfer.json, prefs, tokens, and space-routing JS.
    write_file(
        root,
        "surfer.json",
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
    );
    write_file(
        root,
        "prefs/zen/sample.yaml",
        "- name: zen.alpha\n  value: false\n",
    );
    write_file(
        root,
        "src/zen/tokens/base.tokens.json",
        "{\n  \"space\": {\n    \"--zen-space-2\": { \"value\": \"4px\" }\n  }\n}\n",
    );
    let next_tokens = zen_tokens::generate(root).unwrap();
    write_file(root, zen_tokens::CSS_REL_PATH, &next_tokens.css);
    write_file(root, zen_tokens::STUDIO_REL_PATH, &next_tokens.studio);
    write_file(
        root,
        "src/zen/space-routing/ZenSpaceRoutingManager.sys.mjs",
        "// v2\n",
    );
    write_file(
        root,
        "src/zen/urlbar/ZenSiteSearchDump.json",
        r##"{ "sites": [{ "id": "gh", "name": "GitHub", "domains": ["github.com"], "keywords": ["gh"], "searchUrl": "https://github.com/search?q={searchTerms}", "color": "#8250df" }] }"##,
    );
    git(
        root,
        &["add", "-A", "--", "surfer.json", "prefs", "src/zen"],
    );
    git(root, &["commit", "--quiet", "-m", "v2"]);
    let target = git(root, &["rev-parse", "HEAD"]).trim().to_owned();

    // Restore working tree data files back to base commit before running check & apply --with-data.
    for rel in [
        "prefs/zen/sample.yaml",
        "src/zen/tokens/base.tokens.json",
        zen_tokens::CSS_REL_PATH,
        zen_tokens::STUDIO_REL_PATH,
    ] {
        let content = git(root, &["show", &format!("{base}:{rel}")]);
        write_file(root, rel, &content);
    }
    let _ = fs::remove_file(root.join("src/zen/urlbar/ZenSiteSearchDump.json"));

    // check reports pending review with crate hint and does not modify snapshot.
    let check = run_sync(root, &["check", "--rev", &target]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let check_stdout = String::from_utf8(check.stdout).unwrap();
    assert!(check_stdout.contains("Translate \"surfer.json\""));
    assert!(
        check_stdout.contains("Translate \"src/zen/urlbar/ZenSiteSearchDump.json\""),
        "{check_stdout}"
    );
    assert!(check_stdout.contains("Review \"surfer.json\" -> release config"));
    assert!(check_stdout.contains(
        "Review \"src/zen/space-routing/ZenSpaceRoutingManager.sys.mjs\" -> zen-routing"
    ));
    assert!(
        check_stdout.contains("4 file(s) require review"),
        "{check_stdout}"
    );
    assert_eq!(fs::read_to_string(&snapshot_path).unwrap(), base_snap);

    // Refuse --with-data when local data file has uncommitted edits.
    write_file(
        root,
        "prefs/zen/sample.yaml",
        "- name: zen.alpha\n  value: \"dirty\"\n",
    );
    let dirty = run_sync(root, &["apply", "--rev", &target, "--with-data"]);
    assert!(!dirty.status.success());
    assert!(String::from_utf8_lossy(&dirty.stderr).contains("local edits"));
    assert_eq!(fs::read_to_string(&snapshot_path).unwrap(), base_snap);

    // Restore clean prefs and apply --with-data.
    write_file(
        root,
        "prefs/zen/sample.yaml",
        &git(root, &["show", &format!("{base}:prefs/zen/sample.yaml")]),
    );
    let applied = run_sync(root, &["apply", "--rev", &target, "--with-data"]);
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert!(
        fs::read_to_string(&snapshot_path)
            .unwrap()
            .contains("162.0.2")
    );
    assert!(
        fs::read_to_string(root.join("prefs/zen/sample.yaml"))
            .unwrap()
            .contains("false")
    );
    assert!(
        fs::read_to_string(root.join(zen_tokens::CSS_REL_PATH))
            .unwrap()
            .contains("4px")
    );
    assert!(
        fs::read_to_string(root.join("src/zen/urlbar/ZenSiteSearchDump.json"))
            .unwrap()
            .contains("\"github.com\"")
    );

    // Idempotent second run.
    let second = run_sync(root, &["apply", "--rev", &target, "--with-data"]);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(String::from_utf8_lossy(&second.stdout).contains("No generated Rust changes."));

    // Reject non-fast-forward rollback.
    let rollback = run_sync(root, &["check", "--rev", &base]);
    assert!(!rollback.status.success());
    assert!(String::from_utf8_lossy(&rollback.stderr).contains("non-fast-forward"));

    // Reject hand-edited snapshot.
    fs::write(&snapshot_path, format!("{base_snap}\n// manual edit\n")).unwrap();
    let tampered = run_sync(root, &["verify"]);
    assert!(!tampered.status.success());
    assert!(String::from_utf8_lossy(&tampered.stderr).contains("snapshot differs"));
}

#[test]
fn cli_flags_accept_any_order_and_reject_invalid_combinations() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let base = seed_repo(root);
    let initial_tokens = zen_tokens::generate(root).unwrap();
    write_file(root, zen_tokens::CSS_REL_PATH, &initial_tokens.css);
    write_file(root, zen_tokens::STUDIO_REL_PATH, &initial_tokens.studio);
    git(
        root,
        &[
            "add",
            "src/zen/common/styles/zen-tokens.css",
            "src/zen/tokens/tokens-studio.json",
        ],
    );
    git(root, &["commit", "--quiet", "-m", "tokens"]);
    let rev = git(root, &["rev-parse", "HEAD"]).trim().to_owned();

    // Help works standalone and after a subcommand.
    for args in [&["--help"][..], &["-h"][..], &["apply", "--help"][..]] {
        let out = run_sync(root, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("zen-sync"));
    }

    // Invalid flag combinations fail cleanly with usage.
    for args in [
        &[][..],
        &["bogus"][..],
        &["check", "--with-data"][..],
        &["verify", "--rev", &rev][..],
        &["apply", "--rev"][..],
        &["apply", "--rev", &base, "--rev", &rev][..],
        &["apply", "--with-data", "--with-data"][..],
        &["apply", "--unknown"][..],
    ] {
        let out = run_sync(root, args);
        assert!(!out.status.success(), "expected failure for {args:?}");
    }

    // Create initial snapshot first (empty base without --with-data), then apply --with-data --rev <rev>.
    let first = run_sync(root, &["apply", "--rev", &base]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let reversed = run_sync(root, &["apply", "--with-data", "--rev", &rev]);
    assert!(
        reversed.status.success(),
        "{}",
        String::from_utf8_lossy(&reversed.stderr)
    );
    let verify = run_sync(root, &["verify"]);
    assert!(
        verify.status.success(),
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );
}
