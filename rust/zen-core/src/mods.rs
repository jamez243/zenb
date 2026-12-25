// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Zen Mods helpers mirroring `src/zen/mods/ZenMods.mjs`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Mirrors `` `theme-${aName?.replaceAll(/\s/g, "-")?.replaceAll(/[^A-Za-z_-]+/g, "")}` ``.
pub fn sanitize_mod_name(name: Option<&str>) -> String {
    let Some(raw) = name else {
        return "theme-undefined".to_owned();
    };
    let mut out = String::with_capacity(6 + raw.len());
    out.push_str("theme-");
    for ch in raw.chars() {
        if ch.is_whitespace() {
            out.push('-');
        } else if ch.is_ascii_alphabetic() || ch == '_' || ch == '-' {
            out.push(ch);
        }
    }
    out
}

/// Replaces dots with dashes for mod CSS custom property and attribute names.
pub fn sanitize_pref_property(property: Option<&str>) -> Option<String> {
    property.map(|prop| prop.replace('.', "-"))
}

fn parse_js_number(part: &str) -> Option<f64> {
    let trimmed = part.trim();
    if trimmed.is_empty() {
        return Some(0.0);
    }
    let parsed = trimmed.parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

/// Returns `true` when `v1 < v2` according to `ZenMods.mjs` `#compareVersions`.
pub fn compare_versions(v1: &str, v2: &str) -> bool {
    let parts1: Vec<&str> = v1.split('.').collect();
    let parts2: Vec<&str> = v2.split('.').collect();
    let len = parts1.len().max(parts2.len());
    for i in 0..len {
        let p1 = parts1.get(i).copied().unwrap_or("0");
        let p2 = parts2.get(i).copied().unwrap_or("0");
        match (parse_js_number(p1), parse_js_number(p2)) {
            (Some(n1), Some(n2)) => {
                if n1 < n2 {
                    return true;
                }
                if n1 != n2 {
                    return false;
                }
            }
            _ => {
                if p1 != p2 {
                    return false;
                }
            }
        }
    }
    false
}

/// Composes the theme-store metadata URL for a mod ID.
pub fn compose_mod_api_url(mod_id: &str) -> String {
    format!("https://zen-browser.github.io/theme-store/themes/{mod_id}/theme.json")
}

/// Ensures mod asset URLs are valid absolute `https://` URLs with a host.
pub fn validate_mod_asset_url(url: &str) -> Result<(), &'static str> {
    let trimmed = url.trim();
    let Some((scheme_raw, rest)) = trimmed.split_once(':') else {
        return Err("invalid");
    };
    if scheme_raw.is_empty()
        || !scheme_raw
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic())
        || !scheme_raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return Err("invalid");
    }
    if scheme_raw.eq_ignore_ascii_case("https") {
        let Some(after_slashes) = rest.strip_prefix("//") else {
            return Err("invalid");
        };
        let authority_end = after_slashes
            .find(['/', '?', '#'])
            .unwrap_or(after_slashes.len());
        let authority = &after_slashes[..authority_end];
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        if host.is_empty()
            || host
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\'))
        {
            return Err("invalid");
        }
        if let Some(bracket_end) = host.find(']') {
            if !host.starts_with('[') || bracket_end <= 1 {
                return Err("invalid");
            }
        } else if host.starts_with(':') {
            return Err("invalid");
        }
        return Ok(());
    }
    // Match `new URL(url)` accepting valid non-https schemes before the HTTPS guard.
    if rest.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err("invalid");
    }
    if let Some(after_slashes) = rest.strip_prefix("//") {
        let authority_end = after_slashes
            .find(['/', '?', '#'])
            .unwrap_or(after_slashes.len());
        let authority = &after_slashes[..authority_end];
        if scheme_raw.eq_ignore_ascii_case("http") && authority.is_empty() {
            return Err("invalid");
        }
    }
    Err("non-https")
}

/// Filters out preferences disabled on `current_os`.
pub fn filter_mod_preferences(preferences: &[Value], current_os: &str) -> Vec<Value> {
    preferences
        .iter()
        .filter(|pref| {
            let Some(disabled_on) = pref.get("disabledOn").and_then(Value::as_array) else {
                return true;
            };
            !disabled_on
                .iter()
                .any(|entry| entry.as_str() == Some(current_os))
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModStylesheetEntry {
    pub name: String,
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub readme: Option<String>,
    #[serde(default)]
    pub has_readme_url: bool,
    #[serde(default)]
    pub enabled: Option<bool>,
    pub chrome_css: String,
}

/// Assembles the generated `zen-themes.css` stylesheet verbatim.
pub fn build_mods_stylesheet(timestamp: &str, mods: &[ModStylesheetEntry]) -> String {
    let mut content = String::from("/* Zen Mods - Generated by ZenMods.\n");
    content.push_str("* FILE GENERATED AT: ");
    content.push_str(timestamp);
    content.push('\n');
    content.push_str("* DO NOT EDIT THIS FILE DIRECTLY!\n");
    content.push_str("* Your changes will be overwritten.\n");
    content.push_str("* Instead, go to the preferences and edit the mods there.\n");
    content.push_str("*/\n");

    for entry in mods {
        if entry.enabled == Some(false) {
            continue;
        }
        content.push_str("\n/* Name: ");
        content.push_str(&entry.name);
        content.push_str(" */\n");
        content.push_str("/* Description: ");
        content.push_str(&entry.description);
        content.push_str(" */\n");
        content.push_str("/* Author: @");
        content.push_str(&entry.author);
        content.push_str(" */\n");
        if entry.has_readme_url {
            content.push_str("/* Readme: ");
            content.push_str(entry.readme.as_deref().unwrap_or("undefined"));
            content.push_str(" */\n");
        }
        content.push_str(&entry.chrome_css);
    }

    content.push_str("\n/* End of Zen Mods */\n");
    content
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn sanitizes_mod_names_and_properties() {
        assert_eq!(
            sanitize_mod_name(Some("My Cool Mod 2!")),
            "theme-My-Cool-Mod-"
        );
        assert_eq!(sanitize_mod_name(Some("a_b\tc")), "theme-a_b-c");
        assert_eq!(sanitize_mod_name(None), "theme-undefined");
        assert_eq!(
            sanitize_pref_property(Some("zen.mods.foo.bar")).as_deref(),
            Some("zen-mods-foo-bar")
        );
        assert_eq!(sanitize_pref_property(None), None);
    }

    #[test]
    fn compares_versions_matching_js_semantics() {
        assert!(compare_versions("1.0", "1.0.1"));
        assert!(!compare_versions("1.0.0", "1.0"));
        assert!(!compare_versions("1.10", "1.2"));
        assert!(compare_versions("1.2", "1.10"));
        assert!(!compare_versions("2.0", "1.9.9"));
        assert!(compare_versions("1", "1.0.0.1"));
        assert!(!compare_versions("1.alpha", "1.beta"));
        assert!(!compare_versions("1.0", "1.00"));
        assert!(compare_versions("1..1", "1.0.2"));
    }

    #[test]
    fn validates_mod_urls_and_composes_api_url() {
        assert_eq!(
            compose_mod_api_url("abc-123"),
            "https://zen-browser.github.io/theme-store/themes/abc-123/theme.json"
        );
        assert_eq!(
            validate_mod_asset_url("https://zen-browser.github.io/theme.css"),
            Ok(())
        );
        assert_eq!(validate_mod_asset_url("HTTPS://example.com/a.json"), Ok(()));
        assert_eq!(
            validate_mod_asset_url("http://example.com/theme.css"),
            Err("non-https")
        );
        assert_eq!(
            validate_mod_asset_url("javascript:alert(1)"),
            Err("non-https")
        );
        assert_eq!(
            validate_mod_asset_url("file:///etc/passwd"),
            Err("non-https")
        );
        assert_eq!(validate_mod_asset_url("not a url"), Err("invalid"));
        assert_eq!(validate_mod_asset_url("https://"), Err("invalid"));
        assert_eq!(validate_mod_asset_url("https:///path"), Err("invalid"));
        assert_eq!(validate_mod_asset_url("http://"), Err("invalid"));
    }

    #[test]
    fn filters_preferences_by_os_and_builds_stylesheet() {
        let prefs = vec![
            json!({ "property": "a", "disabledOn": ["macos"] }),
            json!({ "property": "b", "disabledOn": ["linux", "windows"] }),
            json!({ "property": "c" }),
        ];
        let linux = filter_mod_preferences(&prefs, "linux");
        assert_eq!(linux.len(), 2);
        assert_eq!(linux[0]["property"], "a");
        assert_eq!(linux[1]["property"], "c");

        let css = build_mods_stylesheet(
            "Thursday, December 24, 2026",
            &[
                ModStylesheetEntry {
                    name: "Alpha".to_owned(),
                    description: "Desc".to_owned(),
                    author: "dev".to_owned(),
                    readme: Some("https://example.com/readme".to_owned()),
                    has_readme_url: true,
                    enabled: None,
                    chrome_css: "body { color: red; }\n".to_owned(),
                },
                ModStylesheetEntry {
                    name: "Disabled".to_owned(),
                    description: "Skip".to_owned(),
                    author: "dev".to_owned(),
                    readme: None,
                    has_readme_url: false,
                    enabled: Some(false),
                    chrome_css: "body { display: none; }\n".to_owned(),
                },
            ],
        );
        assert!(css.contains("* FILE GENERATED AT: Thursday, December 24, 2026\n"));
        assert!(css.contains("/* Name: Alpha */\n/* Description: Desc */\n/* Author: @dev */\n"));
        assert!(css.contains("/* Readme: https://example.com/readme */\n"));
        assert!(css.contains("body { color: red; }\n"));
        assert!(!css.contains("Disabled"));
        assert!(css.ends_with("\n/* End of Zen Mods */\n"));
    }
}
