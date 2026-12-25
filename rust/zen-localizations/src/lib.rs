// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Keep `CFBundleLocalizations` in macOS `Info.plist.in` in step with `locales/`.
//! Mirrors `scripts/update_mac_localizations.py`.

use std::error::Error;
use std::fs;
use std::path::Path;

pub const TEMPLATE_REL: &str = "engine/browser/app/macbuild/Contents/Info.plist.in";
pub const PATCH_REL: &str = "src/browser/app/macbuild/Contents/Info-plist-in.patch";
pub const LANGUAGES_REL: &str = "locales/supported-languages";

const ANCHOR: &str = "\t<string>English</string>";
const TARGET: &str = "browser/app/macbuild/Contents/Info.plist.in";

fn rename_locale(code: &str) -> &str {
    match code {
        "zh-CN" => "zh-Hans",
        "zh-TW" => "zh-Hant",
        other => other,
    }
}

pub fn expected(root: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let text = fs::read_to_string(root.join(LANGUAGES_REL))?;
    let mut out = vec!["en".to_owned()];
    for line in text.lines() {
        let code = line.trim();
        if !code.is_empty() {
            out.push(rename_locale(code).to_owned());
        }
    }
    Ok(out)
}

pub fn in_patch(root: &Path) -> Result<Option<Vec<String>>, Box<dyn Error>> {
    let path = root.join(PATCH_REL);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)?;
    let codes = text
        .lines()
        .filter_map(|line| {
            let inner = line
                .strip_prefix("+\t\t<string>")
                .and_then(|rest| rest.strip_suffix("</string>"))?;
            (!inner.is_empty() && !inner.contains('<')).then(|| inner.to_owned())
        })
        .collect();
    Ok(Some(codes))
}

pub fn generate(root: &Path) -> Result<usize, Box<dyn Error>> {
    let template_path = root.join(TEMPLATE_REL);
    let content = fs::read_to_string(&template_path)?;
    let lines: Vec<&str> = content.split('\n').collect();
    let anchor = lines
        .iter()
        .position(|line| *line == ANCHOR)
        .ok_or_else(|| format!("{ANCHOR:?} is not in {TEMPLATE_REL}; the template changed"))?;
    if anchor < 2 || anchor + 3 >= lines.len() {
        return Err(format!("{ANCHOR:?} lacks surrounding context lines in {TEMPLATE_REL}").into());
    }

    let locales = expected(root)?;
    let mut added = vec![
        "\t<key>CFBundleLocalizations</key>".to_owned(),
        "\t<array>".to_owned(),
    ];
    for code in &locales {
        added.push(format!("\t\t<string>{code}</string>"));
    }
    added.push("\t</array>".to_owned());

    let before = &lines[anchor - 2..=anchor];
    let mut after_start = anchor + 1;
    if lines.get(after_start) == Some(&"\t<key>CFBundleLocalizations</key>") {
        let mut cursor = after_start + 1;
        while cursor < lines.len() && lines[cursor] != "\t</array>" {
            cursor += 1;
        }
        if cursor >= lines.len() {
            return Err(format!(
                "Existing CFBundleLocalizations block in {TEMPLATE_REL} is missing </array>"
            )
            .into());
        }
        after_start = cursor + 1;
    }
    if after_start + 3 > lines.len() {
        return Err(format!("{ANCHOR:?} lacks surrounding context lines in {TEMPLATE_REL}").into());
    }
    let after = &lines[after_start..after_start + 3];
    let start = anchor - 1;
    let old_count = before.len() + after.len();

    let mut body = vec![
        format!("diff --git a/{TARGET} b/{TARGET}"),
        format!("--- a/{TARGET}"),
        format!("+++ b/{TARGET}"),
        format!(
            "@@ -{start},{old_count} +{start},{} @@",
            old_count + added.len()
        ),
    ];
    for line in before {
        body.push(format!(" {line}"));
    }
    for line in &added {
        body.push(format!("+{line}"));
    }
    for line in after {
        body.push(format!(" {line}"));
    }

    let patch_path = root.join(PATCH_REL);
    if let Some(parent) = patch_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&patch_path, format!("{}\n", body.join("\n")))?;
    Ok(locales.len())
}

pub fn check(root: &Path) -> Result<usize, Box<dyn Error>> {
    let want = expected(root)?;
    let Some(have) = in_patch(root)? else {
        return Err(format!("{PATCH_REL} does not exist. Run without --check.").into());
    };
    if have == want {
        return Ok(want.len());
    }
    let missing: Vec<&str> = want
        .iter()
        .filter(|code| !have.contains(*code))
        .map(String::as_str)
        .collect();
    let extra: Vec<&str> = have
        .iter()
        .filter(|code| !want.contains(*code))
        .map(String::as_str)
        .collect();
    let mut msg = format!("{PATCH_REL} is out of step with {LANGUAGES_REL}.");
    if !missing.is_empty() {
        msg.push_str(&format!("\n  missing: {}", missing.join(", ")));
    }
    if !extra.is_empty() {
        msg.push_str(&format!("\n  unexpected: {}", extra.join(", ")));
    }
    if missing.is_empty() && extra.is_empty() {
        msg.push_str("\n  same locales, different order");
    }
    Err(msg.into())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "zen-localizations-test-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn generate_is_idempotent_on_already_patched_template() {
        let dir = TempDir::new();
        let root = dir.0.as_path();
        let lang_path = root.join(LANGUAGES_REL);
        fs::create_dir_all(lang_path.parent().unwrap()).unwrap();
        fs::write(&lang_path, "fr\nzh-CN\nzh-TW\n").unwrap();

        let template_path = root.join(TEMPLATE_REL);
        fs::create_dir_all(template_path.parent().unwrap()).unwrap();
        fs::write(
            &template_path,
            "<dict>\n\t<key>CFBundleDevelopmentRegion</key>\n\t<string>English</string>\n\t<key>CFBundleDocumentTypes</key>\n\t<array>\n\t\t<dict>\n",
        )
        .unwrap();
        assert_eq!(generate(root).unwrap(), 4);
        let unpatched = fs::read_to_string(root.join(PATCH_REL)).unwrap();

        fs::write(
            &template_path,
            "<dict>\n\t<key>CFBundleDevelopmentRegion</key>\n\t<string>English</string>\n\t<key>CFBundleLocalizations</key>\n\t<array>\n\t\t<string>en</string>\n\t\t<string>fr</string>\n\t</array>\n\t<key>CFBundleDocumentTypes</key>\n\t<array>\n\t\t<dict>\n",
        )
        .unwrap();
        assert_eq!(generate(root).unwrap(), 4);
        let patched = fs::read_to_string(root.join(PATCH_REL)).unwrap();
        assert_eq!(patched, unpatched);
        assert_eq!(check(root).unwrap(), 4);
    }
}
