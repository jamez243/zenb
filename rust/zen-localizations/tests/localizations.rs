// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn checks_repository_patch_all_41_localizations() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(zen_localizations::check(&repo_root).unwrap(), 41);
}

#[test]
fn generates_patch_with_chinese_renames_and_passes_check() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("zen-l10n-test-{unique}"));
    let template = root.join(zen_localizations::TEMPLATE_REL);
    let languages = root.join(zen_localizations::LANGUAGES_REL);
    fs::create_dir_all(template.parent().unwrap()).unwrap();
    fs::create_dir_all(languages.parent().unwrap()).unwrap();

    fs::write(&languages, "de\nzh-CN\nzh-TW\n").unwrap();
    fs::write(
        &template,
        "<?xml version=\"1.0\"?>\n<plist>\n<dict>\n\t<key>CFBundleDevelopmentRegion</key>\n\t<string>English</string>\n\t<key>CFBundleDocumentTypes</key>\n\t<array>\n\t\t<dict>\n",
    )
    .unwrap();

    assert_eq!(zen_localizations::generate(&root).unwrap(), 4);
    assert_eq!(zen_localizations::check(&root).unwrap(), 4);
    let patch = fs::read_to_string(root.join(zen_localizations::PATCH_REL)).unwrap();
    assert!(patch.contains("+\t\t<string>en</string>\n"));
    assert!(patch.contains("+\t\t<string>zh-Hans</string>\n"));
    assert!(patch.contains("+\t\t<string>zh-Hant</string>\n"));
    let _ = fs::remove_dir_all(&root);
}
