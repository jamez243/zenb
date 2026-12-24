// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Translates declarative upstream Zen metadata (`surfer.json`, `prefs/*.yaml`,
//! and `ZenUpdates.mjs` notification policy) into deterministic Rust source.

mod schema;
mod update;

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use schema::{Preference, SiteSearchDump, SurferConfig};

pub use update::{UPDATE_PATH, generate_update_policy};

pub const SITE_SEARCH_PATH: &str = "src/zen/urlbar/ZenSiteSearchDump.json";

pub fn supports(path: &Path) -> bool {
    if path == Path::new("surfer.json") || path == Path::new(SITE_SEARCH_PATH) {
        return true;
    }
    path.starts_with("prefs")
        && matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        )
}

fn collect_pref_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_pref_files(&path, out)?;
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        ) {
            out.push(path);
        }
    }
    Ok(())
}

fn fmt_opt_str(val: &Option<String>) -> String {
    match val {
        Some(s) => format!("Some({s:?})"),
        None => "None".to_owned(),
    }
}

pub fn generate(root: &Path) -> Result<String, Box<dyn Error>> {
    let surfer: SurferConfig =
        serde_json::from_str(&fs::read_to_string(root.join("surfer.json"))?)?;

    let mut pref_files = Vec::new();
    let prefs_dir = root.join("prefs");
    if prefs_dir.is_dir() {
        collect_pref_files(&prefs_dir, &mut pref_files)?;
    }

    let mut prefs: Vec<(String, Preference)> = Vec::new();
    for path in pref_files {
        let rel = path
            .strip_prefix(root)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let text = fs::read_to_string(&path)?;
        let parsed: Vec<Preference> = serde_yaml::from_str(&text)
            .map_err(|err| format!("{rel}: failed to parse YAML: {err}"))?;
        for pref in parsed {
            prefs.push((rel.clone(), pref));
        }
    }
    prefs.sort_by(|(pa, a), (pb, b)| a.name.cmp(&b.name).then_with(|| pa.cmp(pb)));

    let mut out = format!(
        r#"
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseMetadata {{
    pub app_id: &'static str,
    pub binary_name: &'static str,
    pub product: &'static str,
    pub version: &'static str,
    pub candidate: &'static str,
    pub candidate_build: u32,
    pub update_hostname: &'static str,
    pub release_display_version: &'static str,
    pub twilight_display_version: &'static str,
    pub github_repo: &'static str,
}}

#[allow(dead_code)]
pub const RELEASE: ReleaseMetadata = ReleaseMetadata {{
    app_id: {:?},
    binary_name: {:?},
    product: {:?},
    version: {:?},
    candidate: {:?},
    candidate_build: {},
    update_hostname: {:?},
    release_display_version: {:?},
    twilight_display_version: {:?},
    github_repo: {:?},
}};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefDef {{
    pub name: &'static str,
    pub value: &'static str,
    pub source: &'static str,
    pub kind: Option<&'static str>,
    pub condition: Option<&'static str>,
    pub hidden: bool,
    pub cpptype: Option<&'static str>,
    pub mirror: Option<&'static str>,
    pub locked: bool,
    pub sticky: bool,
}}

#[allow(dead_code)]
pub static PREFS: &[PrefDef] = &[
"#,
        surfer.app_id,
        surfer.binary_name,
        surfer.version.product,
        surfer.version.version,
        surfer.version.candidate,
        surfer.version.candidate_build,
        surfer.update_hostname,
        surfer.brands.release.release.display_version,
        surfer.brands.twilight.release.display_version,
        surfer.brands.release.release.github.repo,
    );

    for (source, pref) in &prefs {
        let _ = writeln!(
            out,
            "    PrefDef {{ name: {:?}, value: {:?}, source: {:?}, kind: {}, condition: {}, hidden: {}, cpptype: {}, mirror: {}, locked: {}, sticky: {} }},",
            pref.name,
            pref.value,
            source,
            fmt_opt_str(&pref.r#type),
            fmt_opt_str(&pref.condition),
            pref.hidden.unwrap_or(false),
            fmt_opt_str(&pref.cpptype),
            fmt_opt_str(&pref.mirror),
            pref.locked.unwrap_or(false),
            pref.sticky.unwrap_or(false),
        );
    }

    out.push_str(
        r#"];

#[allow(dead_code)]
pub fn pref(name: &str) -> Option<&'static PrefDef> {
    PREFS.iter().find(|entry| entry.name == name)
}
"#,
    );

    let site_search_path = root.join(SITE_SEARCH_PATH);
    if site_search_path.is_file() {
        out.push_str(&generate_site_search(&site_search_path)?);
    }
    Ok(out)
}

fn is_valid_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

fn generate_site_search(path: &Path) -> Result<String, Box<dyn Error>> {
    let dump: SiteSearchDump = serde_json::from_str(&fs::read_to_string(path)?)?;
    let mut seen = std::collections::HashSet::new();
    let mut out = String::from(
        r#"
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteSearchDef {
    pub id: &'static str,
    pub name: &'static str,
    pub domains: &'static [&'static str],
    pub keywords: &'static [&'static str],
    pub search_url: &'static str,
    pub color: &'static str,
}

#[allow(dead_code)]
pub static SITE_SEARCH_SITES: &[SiteSearchDef] = &[
"#,
    );
    for site in dump.sites {
        if site.id.is_empty() || site.name.is_empty() {
            return Err(format!("{SITE_SEARCH_PATH}: site entry missing id or name").into());
        }
        if !seen.insert(site.id.clone()) {
            return Err(format!("{SITE_SEARCH_PATH}: duplicate site id {:?}", site.id).into());
        }
        if !site.search_url.starts_with("https://") || !site.search_url.contains("{searchTerms}") {
            return Err(format!(
                "{SITE_SEARCH_PATH}: invalid searchUrl {:?} for {:?}",
                site.search_url, site.id
            )
            .into());
        }
        if !is_valid_hex_color(&site.color) {
            return Err(format!(
                "{SITE_SEARCH_PATH}: invalid color {:?} for {:?}",
                site.color, site.id
            )
            .into());
        }
        let domains = site
            .domains
            .iter()
            .map(|d| format!("{d:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let keywords = site
            .keywords
            .iter()
            .map(|k| format!("{k:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            out,
            "    SiteSearchDef {{ id: {:?}, name: {:?}, domains: &[{domains}], keywords: &[{keywords}], search_url: {:?}, color: {:?} }},",
            site.id, site.name, site.search_url, site.color
        );
    }
    out.push_str("];\n");
    Ok(out)
}
