// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::fs;
use std::path::Path;

#[test]
fn matches_repository_css_and_tokens_studio_byte_for_byte() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let generated = zen_tokens::generate(&repo_root).unwrap();
    assert!(generated.count > 0);
    let expected_css = fs::read_to_string(repo_root.join(zen_tokens::CSS_REL_PATH)).unwrap();
    let expected_studio = fs::read_to_string(repo_root.join(zen_tokens::STUDIO_REL_PATH)).unwrap();
    assert_eq!(generated.css, expected_css, "zen-tokens.css mismatch");
    assert_eq!(
        generated.studio, expected_studio,
        "tokens-studio.json mismatch"
    );
    assert!(generated.rust.contains("pub static TOKENS: &[Token]"));
    assert!(zen_tokens::supports(Path::new(
        "src/zen/tokens/base.tokens.json"
    )));
    assert!(!zen_tokens::supports(Path::new(
        "src/zen/tokens/tokens-studio.json"
    )));
}
