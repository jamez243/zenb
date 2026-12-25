// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::error::Error;
use std::path::Path;

fn run() -> Result<(), Box<dyn Error>> {
    let check_mode = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--check" => true,
        [flag] if flag == "-h" || flag == "--help" => {
            println!("usage: zen-localizations [--check]");
            return Ok(());
        }
        _ => return Err("usage: zen-localizations [--check]".into()),
    };
    let root = Path::new(".");
    if check_mode {
        let count = zen_localizations::check(root)?;
        println!(
            "{} lists all {count} localizations.",
            zen_localizations::PATCH_REL
        );
    } else {
        let count = zen_localizations::generate(root)?;
        println!(
            "Wrote {} with {count} localizations.",
            zen_localizations::PATCH_REL
        );
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
