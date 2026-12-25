// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Synchronize a Rust snapshot without checking out or running upstream code.

mod data;

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Component, Path};
use std::process::Command;

use tempfile::{NamedTempFile, tempdir};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const UPSTREAM: &str = "https://github.com/zen-browser/desktop.git";
const BRANCH: &str = "refs/heads/dev";
const SNAPSHOT: &str = "rust/zen-upstream/src/generated.rs";
const REVIEWED: &str = "rust/reviewed-revision";
const POLICY: &str = zen_generate::UPDATE_PATH;
const HEADER: &str = "// Zen source revision: ";
const USAGE: &str = "zen-sync check|apply [--rev <local full commit SHA>] [--with-data (apply only)]\nzen-sync verify";

pub(crate) const MAX_FILE_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_TOTAL_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn git(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output.stdout)
}

fn commit(id: &str) -> Result<&str> {
    if id.len() != 40
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || git(&["cat-file", "-t", id])? != b"commit\n"
    {
        return Err(
            format!("expected a complete, locally available commit SHA, got {id:?}").into(),
        );
    }
    Ok(id)
}

fn upstream() -> Result<String> {
    const TRACKING: &str = "refs/zen-sync/dev";
    git(&[
        "fetch",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-recurse-submodules",
        UPSTREAM,
        &format!("{BRANCH}:{TRACKING}"),
    ])?;
    Ok(String::from_utf8(git(&["rev-parse", TRACKING])?)?
        .trim()
        .to_owned())
}

fn supported(path: &str) -> bool {
    let p = Path::new(path);
    zen_generate::supports(p) || zen_tokens::supports(p)
}

fn review_hint(path: &str) -> &'static str {
    if path.starts_with("src/zen/space-routing/") {
        " -> zen-routing"
    } else if path == "src/zen/split-view/ZenViewSplitter.mjs" {
        " -> zen-core::split"
    } else if path == "src/zen/boosts/nsZenBoostsColorFilter.cpp"
        || path == "src/zen/boosts/ZenBoostsManager.sys.mjs"
    {
        " -> zen-core::boosts"
    } else if path == "src/zen/share/ZenShareClient.sys.mjs"
        || path == "src/zen/share/ZenShareManager.mjs"
        || path == "src/zen/share/share.schema.json"
    {
        " -> zen-core::share"
    } else if path == "src/zen/mods/ZenMods.mjs" {
        " -> zen-core::mods"
    } else if path == "src/zen/live-folders/providers/RssLiveFolder.sys.mjs"
        || path == "src/zen/live-folders/providers/GithubLiveFolder.sys.mjs"
        || path == "src/zen/live-folders/ZenLiveFoldersManager.sys.mjs"
    {
        " -> zen-core::live_folders"
    } else if path == "src/zen/sync/ZenSpacesSyncModel.sys.mjs"
        || path == "src/zen/sync/ZenSpacesSyncApplier.sys.mjs"
    {
        " -> zen-core::sync"
    } else if path == "src/zen/spaces/ZenGradientGenerator.mjs" {
        " -> zen-core::gradient"
    } else if path == "src/zen/urlbar/ZenSiteSearch.sys.mjs"
        || path == "src/zen/urlbar/ZenUBResultsLearner.sys.mjs"
        || path == "src/zen/urlbar/ZenUBActionsProvider.sys.mjs"
        || path == "src/zen/urlbar/ZenUBSidebarProvider.sys.mjs"
        || path == "src/zen/urlbar/ZenUBSpacesProvider.sys.mjs"
        || path == "src/zen/urlbar/ZenUrlbarController.mjs"
        || path == "src/zen/urlbar/ZenSiteDataPanel.sys.mjs"
    {
        " -> zen-core::urlbar"
    } else if path == "src/zen/kbs/ZenKeyboardShortcuts.sys.mjs" {
        " -> zen-core::kbs"
    } else if path == "src/zen/migration/ZenMigrationUtils.sys.mjs" {
        " -> zen-core::migration"
    } else if path.starts_with("src/zen/integrations/providers/") {
        " -> zen-core::integrations"
    } else if path == "src/zen/library/ZenLibraryUtils.sys.mjs" {
        " -> zen-core::library"
    } else if path == "src/zen/little-window/ZenLittleWindow.sys.mjs" {
        " -> zen-core::little_window"
    } else if path == "src/zen/sessionstore/ZenSessionManager.sys.mjs" {
        " -> zen-core::session"
    } else if path == "src/zen/media/ZenMediaController.sys.mjs" {
        " -> zen-core::media"
    } else if path == "src/zen/browser-toolbar/ZenBrowserToolbar.sys.mjs"
        || path == "src/zen/browser-toolbar/ZenPortraitCapture.sys.mjs"
    {
        " -> zen-core::toolbar"
    } else if path == "src/zen/common/modules/ZenUIManager.mjs"
        || path == "src/zen/glance/ZenGlanceManager.mjs"
        || path == "src/zen/downloads/ZenDownloadAnimation.mjs"
        || path == "src/zen/spaces/ZenSpacesSwipe.mjs"
        || path == "src/zen/spaces/ZenSpaceAddSwipe.mjs"
    {
        " -> zen-core::motion"
    } else if path == "src/zen/common/sys/ZenContainerFetch.sys.mjs" {
        " -> zen-core::fetch"
    } else if path == "src/zen/settings/sections/ZenSettingsShortcuts.mjs"
        || path == "src/zen/settings/sections/ZenSettingsLinks.mjs"
        || path == "src/zen/settings/sections/ZenSettingsFilter.mjs"
    {
        " -> zen-core::settings"
    } else if path.starts_with("configs/dumps/") || path == "scripts/update_service_dumps.py" {
        " -> zen-dumps"
    } else if path == "locales/supported-languages" || path == "scripts/update_mac_localizations.py"
    {
        " -> zen-localizations"
    } else if path.starts_with("src/zen/tokens/")
        || path == "scripts/build_tokens.mjs"
        || path == "scripts/tokens_studio.mjs"
    {
        " -> zen-tokens"
    } else if path == POLICY {
        " -> zen-generate::update"
    } else if path == "surfer.json" {
        " -> release config"
    } else {
        ""
    }
}

fn forward(old: &str, new: &str) -> Result<()> {
    if old != new && git(&["merge-base", "--is-ancestor", old, new]).is_err() {
        return Err(
            format!("refusing non-fast-forward or incomplete history: {old} -> {new}").into(),
        );
    }
    Ok(())
}

fn changes(old: &str, new: &str) -> Result<Vec<String>> {
    let output = git(&[
        "diff",
        "--no-ext-diff",
        "--no-renames",
        "--name-only",
        "-z",
        old,
        new,
        "--",
    ])?;
    Ok(String::from_utf8(output)?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect())
}

// Extract only allowlisted regular blobs. Never unpack an untrusted tar, follow
// symlinks, execute filters or allow attribute rules to rewrite inputs.
fn extract(rev: &str, root: &Path) -> Result<()> {
    let entries = git(&[
        "ls-tree",
        "-rlz",
        rev,
        "--",
        "prefs",
        "surfer.json",
        POLICY,
        zen_generate::SITE_SEARCH_PATH,
        "src/zen/tokens",
    ])?;
    let mut total = 0usize;
    for entry in std::str::from_utf8(&entries)?.split_terminator('\0') {
        let (info, path) = entry.split_once('\t').ok_or("invalid tree entry")?;
        if !supported(path) && path != POLICY {
            continue;
        }
        let fields: Vec<_> = info.split_ascii_whitespace().collect();
        if !matches!(fields.as_slice(), ["100644", "blob", _, _])
            || path.contains(['\\', ':'])
            || !Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("unsafe source entry {path:?}").into());
        }
        let size = fields[3].parse::<usize>()?;
        if size > MAX_FILE_BYTES || total + size > MAX_TOTAL_BYTES {
            return Err("unexpectedly large Zen inputs".into());
        }
        total += size;
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::File::create_new(file)?.write_all(&git(&["cat-file", "blob", fields[2]])?)?;
    }
    Ok(())
}

fn generate(rev: &str) -> Result<String> {
    let dir = tempdir()?;
    extract(rev, dir.path())?;
    let data = zen_generate::generate(dir.path())?;
    let policy = zen_generate::generate_update_policy(dir.path())?;
    let tokens = zen_tokens::generate(dir.path())?.rust;
    Ok(format!("{HEADER}{rev}\n{data}\n{policy}\n{tokens}"))
}

fn validate_and_apply(
    previous: Option<&str>,
    next: &str,
    data_range: Option<(&str, &str)>,
) -> Result<()> {
    let path = Path::new(SNAPSHOT);
    let mut candidate = NamedTempFile::new_in(path.parent().unwrap())?;
    candidate.write_all(next.as_bytes())?;
    candidate.flush()?;
    let check = tempdir()?;
    let status = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-name",
            "zen_candidate",
            "--crate-type=lib",
            "--emit=metadata",
        ])
        .arg("--out-dir")
        .arg(check.path())
        .arg(candidate.path())
        .status()?;
    if !status.success() {
        return Err("Rust validation failed. No changes applied.".into());
    }
    if let Some((base, target)) = data_range {
        return data::apply(base, target, path, previous, candidate);
    }
    if let Some(old) = previous {
        if fs::read_to_string(path)? != old {
            return Err("snapshot changed during validation".into());
        }
        candidate.persist(path)?;
    } else {
        candidate.persist_noclobber(path)?;
    }
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{USAGE}");
        return Ok(());
    }
    let Some(mode) = args.first().map(String::as_str) else {
        return Err(USAGE.into());
    };
    if !matches!(mode, "check" | "apply" | "verify") {
        return Err(USAGE.into());
    }
    let mut with_data = false;
    let mut rev_arg: Option<String> = None;
    let mut idx = 1;
    while idx < args.len() {
        match args[idx].as_str() {
            "--with-data" => {
                if mode != "apply" || with_data {
                    return Err(USAGE.into());
                }
                with_data = true;
                idx += 1;
            }
            "--rev" => {
                if mode == "verify" || rev_arg.is_some() {
                    return Err(USAGE.into());
                }
                let Some(value) = args.get(idx + 1) else {
                    return Err(USAGE.into());
                };
                if value.starts_with('-') {
                    return Err(USAGE.into());
                }
                rev_arg = Some(value.clone());
                idx += 2;
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = String::from_utf8(git(&["rev-parse", "--show-toplevel"])?)?;
    std::env::set_current_dir(root.trim_end())?;

    // A fresh clone of the fork may not have the previously translated
    // upstream commit yet. Fetch its history before checking the baseline.
    let target = if mode == "verify" {
        None
    } else if let Some(rev) = rev_arg {
        Some(rev)
    } else {
        Some(upstream()?)
    };

    let reviewed = fs::read_to_string(REVIEWED)?;
    let reviewed = commit(reviewed.trim())?;
    let previous = match fs::read_to_string(SNAPSHOT) {
        Ok(source) => Some(source),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && mode == "apply" && !with_data => {
            None
        }
        Err(err) => return Err(err.into()),
    };
    let old = match previous.as_deref() {
        Some(source) => commit(
            source
                .lines()
                .next()
                .and_then(|line| line.strip_prefix(HEADER))
                .ok_or("missing generated snapshot header")?,
        )?,
        None => reviewed,
    };
    if let Some(source) = &previous
        && *source != generate(old)?
    {
        return Err(
            "snapshot differs from its source. Preserve edits and reconcile the generator before continuing."
                .into(),
        );
    }
    let Some(target) = target else {
        println!("Verified generated Rust at {old}");
        return Ok(());
    };
    let new = commit(&target)?;
    forward(old, new)?;
    forward(reviewed, new)?;
    let changed = changes(old, new)?;
    let mut regenerate = previous.is_none();
    println!("Generated baseline {old}\nZen dev target {new}");
    for file in changed
        .iter()
        .filter(|p| supported(p) || p.as_str() == POLICY)
    {
        regenerate = true;
        println!("Translate {file:?}");
    }
    // A separate manual baseline prevents an automated update from silently
    // acknowledging a mixed commit's JS, C++, patches or assets.
    // Release metadata is translated into Rust, but bumping Gecko and
    // switching the fork's release configuration still need explicit review.
    let pending = changes(reviewed, new)?;
    let mut count = 0usize;
    for file in pending
        .iter()
        .filter(|p| !supported(p) || p.as_str() == "surfer.json")
    {
        count += 1;
        println!("Review {file:?}{}", review_hint(file));
    }
    println!("{count} file(s) require review since {reviewed}");
    if regenerate {
        let next = generate(new)?;
        if mode == "apply" {
            validate_and_apply(previous.as_deref(), &next, with_data.then_some((old, new)))?;
            println!("Updated {SNAPSHOT} at {new}");
        } else {
            println!(
                "Generated Rust update available. Run zen-sync apply to validate and write it."
            );
        }
    } else {
        println!("No generated Rust changes.");
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("zen-sync: {err}");
        std::process::exit(1);
    }
}
