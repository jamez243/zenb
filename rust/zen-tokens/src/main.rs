// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::error::Error;
use std::fs;
use std::path::Path;

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn run() -> Result<(), Box<dyn Error>> {
    let check = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--check" => true,
        [flag] if flag == "-h" || flag == "--help" => {
            println!("usage: zen-tokens [--check]");
            return Ok(());
        }
        _ => return Err("usage: zen-tokens [--check]".into()),
    };
    let root = Path::new(".");
    let generated = zen_tokens::generate(root)?;
    let outputs = [
        (root.join(zen_tokens::CSS_REL_PATH), generated.css),
        (root.join(zen_tokens::STUDIO_REL_PATH), generated.studio),
    ];
    if check {
        let stale: Vec<String> = outputs
            .iter()
            .filter(|(path, text)| read_or_empty(path) != *text)
            .map(|(path, _)| path.display().to_string())
            .collect();
        if !stale.is_empty() {
            return Err(format!(
                "Out of date: {}\nRun `npm run tokens` and commit the result.",
                stale.join(", ")
            )
            .into());
        }
        println!("Verified {} design tokens.", generated.count);
        return Ok(());
    }
    for (path, text) in outputs {
        fs::write(path, text)?;
    }
    println!("Wrote {} design tokens.", generated.count);
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
