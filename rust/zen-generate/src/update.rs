// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Strict fail-closed parser for `src/zen/common/modules/ZenUpdates.mjs`.

use std::error::Error;
use std::fs;
use std::path::Path;

pub const UPDATE_PATH: &str = "src/zen/common/modules/ZenUpdates.mjs";

const EAGER_IMPORT: &str = r#"import createSidebarNotification from "chrome://browser/content/zen-components/ZenSidebarNotification.mjs";"#;

const EXPECTED_GUARD: &str = "if ( version === lastVersion || gZenUIManager.testingEnabled || !Services.prefs.getBoolPref(ZEN_UPDATE_SHOW, true) )";

struct Parser {
    source: String,
}

impl Parser {
    fn new(raw: &str) -> Self {
        let mut source = String::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            source.push_str(trimmed);
            source.push('\n');
        }
        Self { source }
    }

    fn take(&mut self, prefix: &str) -> bool {
        if let Some(rest) = self.source.strip_prefix(prefix) {
            self.source = rest.trim_start().to_owned();
            true
        } else {
            false
        }
    }

    fn take_string_const(&mut self, name: &str) -> Result<String, Box<dyn Error>> {
        let head = format!("const {name} = \"");
        let rest = self
            .source
            .strip_prefix(&head)
            .ok_or_else(|| format!("expected string constant {name} in {UPDATE_PATH}"))?;
        let end = rest
            .find("\";")
            .ok_or_else(|| format!("unterminated string constant {name} in {UPDATE_PATH}"))?;
        let value = rest[..end].to_owned();
        if value.contains(['"', '\\', '\n']) {
            return Err(format!("unsupported escape in constant {name}").into());
        }
        self.source = rest[end + 2..].trim_start().to_owned();
        Ok(value)
    }

    fn take_u64_const(&mut self, name: &str) -> Result<u64, Box<dyn Error>> {
        let head = format!("const {name} = ");
        let rest = self
            .source
            .strip_prefix(&head)
            .ok_or_else(|| format!("expected numeric constant {name} in {UPDATE_PATH}"))?;
        let end = rest
            .find(';')
            .ok_or_else(|| format!("unterminated numeric constant {name} in {UPDATE_PATH}"))?;
        let value = rest[..end].trim().parse::<u64>()?;
        self.source = rest[end + 1..].trim_start().to_owned();
        Ok(value)
    }
}

fn normalize_ws(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn generate_update_policy(root: &Path) -> Result<String, Box<dyn Error>> {
    let raw = fs::read_to_string(root.join(UPDATE_PATH))?;
    let mut parser = Parser::new(&raw);

    // Before gh-17491 the same policy used an eager sidebar import.
    parser.take(EAGER_IMPORT);

    let update_pref = parser.take_string_const("ZEN_UPDATE_PREF")?;
    let build_id_pref = parser.take_string_const("ZEN_BUILD_ID_PREF")?;
    let update_show = parser.take_string_const("ZEN_UPDATE_SHOW")?;
    let timeout_ms = parser.take_u64_const("ZEN_UPDATE_NOTIFICATION_TIMEOUT_MS")?;

    let normalized = normalize_ws(&parser.source);
    if !normalized.contains("export default function checkForZenUpdates()")
        || !normalized
            .contains("const lastVersion = Services.prefs.getStringPref(ZEN_UPDATE_PREF, \"\");")
        || !normalized.contains("Services.prefs.setStringPref(ZEN_UPDATE_PREF, version);")
        || !normalized.contains(EXPECTED_GUARD)
    {
        return Err(format!(
            "{UPDATE_PATH} update notification guard changed; review and update zen-generate"
        )
        .into());
    }

    Ok(format!(
        r#"
#[allow(dead_code)]
pub const ZEN_UPDATE_PREF: &str = {update_pref:?};
#[allow(dead_code)]
pub const ZEN_BUILD_ID_PREF: &str = {build_id_pref:?};
#[allow(dead_code)]
pub const ZEN_UPDATE_SHOW: &str = {update_show:?};
#[allow(dead_code)]
pub const ZEN_UPDATE_NOTIFICATION_TIMEOUT_MS: u64 = {timeout_ms};

#[allow(dead_code)]
pub fn show_update(version: &str, last_version: &str, testing: bool, enabled: bool) -> bool {{
    version != last_version && !testing && enabled
}}
"#
    ))
}
