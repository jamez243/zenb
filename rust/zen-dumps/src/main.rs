// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::error::Error;
use std::fs;
use std::path::Path;

const DUMPS_FOLDER: &str = "configs/dumps";
const ENGINE_DUMPS_FOLDER: &str = "engine/services/settings/dumps/main";

fn run() -> Result<(), Box<dyn Error>> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => {}
        [flag] if flag == "-h" || flag == "--help" => {
            println!("usage: zen-dumps");
            return Ok(());
        }
        _ => return Err("usage: zen-dumps".into()),
    }
    let mut entries: Vec<_> = fs::read_dir(DUMPS_FOLDER)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let filename = entry.file_name();
        let Some(name) = filename.to_str() else {
            continue;
        };
        if !name.ends_with(".json") {
            continue;
        }
        let updates = zen_dumps::parse_json_with_comments(&fs::read_to_string(entry.path())?)?;
        let original_path = Path::new(ENGINE_DUMPS_FOLDER).join(name);
        if !original_path.exists() {
            return Err(
                format!("Original dump file not found: {}", original_path.display()).into(),
            );
        }
        let original_text = fs::read_to_string(&original_path)?;
        let filtered: String = original_text
            .lines()
            .filter(|line| !line.trim_start_matches(' ').starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let original: serde_json::Value = serde_json::from_str(&filtered)?;
        let merged = zen_dumps::merge_dumps(&original, &updates)?;
        fs::write(&original_path, serde_json::to_string_pretty(&merged)?)?;
        println!("Updated dump: {name}");
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
