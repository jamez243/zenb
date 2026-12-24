// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Safely synchronizes declarative upstream `prefs/` and `src/zen/tokens/`
//! data files alongside a validated generated Rust snapshot.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Component, Path};

use tempfile::{NamedTempFile, tempdir};

use crate::{MAX_FILE_BYTES, MAX_TOTAL_BYTES, git};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn is_data_file(path: &str) -> bool {
    if path == zen_generate::SITE_SEARCH_PATH {
        return true;
    }
    let p = Path::new(path);
    if zen_tokens::supports(p) {
        return true;
    }
    p.starts_with("prefs") && matches!(p.extension().and_then(|e| e.to_str()), Some("yaml" | "yml"))
}

fn validate_path(path: &str) -> Result<()> {
    if path.contains(['\\', ':'])
        || !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("unsafe data path {path:?}").into());
    }
    Ok(())
}

fn read_commit_blob(rev: &str, path: &str) -> Result<Vec<u8>> {
    git(&["cat-file", "blob", &format!("{rev}:{path}")])
}

fn parse_changes(base: &str, target: &str) -> Result<Vec<(String, String)>> {
    let raw = git(&[
        "diff",
        "--no-ext-diff",
        "--no-renames",
        "--name-status",
        "-z",
        base,
        target,
        "--",
        "prefs",
        "src/zen/tokens",
        zen_generate::SITE_SEARCH_PATH,
    ])?;
    let mut parts = std::str::from_utf8(&raw)?.split_terminator('\0');
    let mut out = Vec::new();
    while let Some(status) = parts.next() {
        let path = parts
            .next()
            .ok_or("malformed git diff --name-status output")?;
        if is_data_file(path) {
            validate_path(path)?;
            out.push((status.to_owned(), path.to_owned()));
        }
    }
    Ok(out)
}

fn extract_target_blob_list(target: &str, paths: &[&str]) -> Result<Vec<(String, Vec<u8>)>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["ls-tree", "-rlz", target, "--"];
    args.extend_from_slice(paths);
    let raw = git(&args)?;
    let mut total = 0usize;
    let mut blobs = Vec::new();
    for entry in std::str::from_utf8(&raw)?.split_terminator('\0') {
        let (info, path) = entry.split_once('\t').ok_or("invalid tree entry")?;
        if !is_data_file(path) {
            continue;
        }
        validate_path(path)?;
        let fields: Vec<_> = info.split_ascii_whitespace().collect();
        if !matches!(fields.as_slice(), ["100644", "blob", _, _]) {
            return Err(format!("unsafe source entry {path:?}").into());
        }
        let size = fields[3].parse::<usize>()?;
        if size > MAX_FILE_BYTES || total + size > MAX_TOTAL_BYTES {
            return Err("unexpectedly large Zen data inputs".into());
        }
        total += size;
        blobs.push((path.to_owned(), git(&["cat-file", "blob", fields[2]])?));
    }
    Ok(blobs)
}

pub fn apply(
    base: &str,
    target: &str,
    snapshot_path: &Path,
    previous: Option<&str>,
    candidate: NamedTempFile,
) -> Result<()> {
    let changes = parse_changes(base, target)?;
    let tokens_changed = changes
        .iter()
        .any(|(_, path)| zen_tokens::supports(Path::new(path)));

    // Verify no local edits would be clobbered before modifying anything.
    for (status, path) in &changes {
        let work_path = Path::new(path);
        match status.as_str() {
            "A" => {
                if work_path.exists() {
                    return Err(
                        format!("refusing to overwrite untracked local file {path:?}").into(),
                    );
                }
            }
            "M" | "D" => {
                let expected = read_commit_blob(base, path)?;
                let actual = fs::read(work_path)
                    .map_err(|err| format!("cannot read {path:?} to verify clean state: {err}"))?;
                if actual != expected {
                    return Err(format!(
                        "refusing to overwrite local edits in {path:?}; commit or revert them first"
                    )
                    .into());
                }
            }
            other => {
                return Err(format!("unsupported diff status {other:?} for {path:?}").into());
            }
        }
    }

    if tokens_changed {
        for generated_path in [zen_tokens::CSS_REL_PATH, zen_tokens::STUDIO_REL_PATH] {
            let work_path = Path::new(generated_path);
            if work_path.exists() {
                let expected = read_commit_blob(base, generated_path)?;
                let actual = fs::read(work_path)?;
                if actual != expected {
                    return Err(
                        format!("refusing to overwrite local edits in {generated_path:?}").into(),
                    );
                }
            }
        }
    }

    // Build regenerated token outputs in isolation before mutating the working tree.
    let regenerated_tokens = if tokens_changed {
        let stage = tempdir()?;
        let token_blobs = extract_target_blob_list(target, &["src/zen/tokens"])?;
        for (path, bytes) in token_blobs {
            let dest = stage.path().join(path);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::File::create_new(dest)?.write_all(&bytes)?;
        }
        Some(zen_tokens::generate(stage.path())?)
    } else {
        None
    };

    // Fetch all added/modified blobs before writing any of them.
    let to_write_paths: Vec<&str> = changes
        .iter()
        .filter(|(status, _)| status == "A" || status == "M")
        .map(|(_, path)| path.as_str())
        .collect();
    let blobs_to_write = extract_target_blob_list(target, &to_write_paths)?;

    if let Some(old) = previous
        && fs::read_to_string(snapshot_path)? != old
    {
        return Err("snapshot changed during validation".into());
    }

    for (path, bytes) in blobs_to_write {
        let dest = Path::new(&path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dest, bytes)?;
    }
    for (status, path) in &changes {
        if status == "D" {
            fs::remove_file(path)?;
        }
    }
    if let Some(tokens) = regenerated_tokens {
        let css_path = Path::new(zen_tokens::CSS_REL_PATH);
        if let Some(parent) = css_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(css_path, tokens.css)?;
        let studio_path = Path::new(zen_tokens::STUDIO_REL_PATH);
        if let Some(parent) = studio_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(studio_path, tokens.studio)?;
    }

    if previous.is_some() {
        candidate.persist(snapshot_path)?;
    } else {
        candidate.persist_noclobber(snapshot_path)?;
    }
    Ok(())
}
