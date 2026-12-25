// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RawTokenValue {
    Literal(String),
    LightDark { light: String, dark: String },
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawTokenDef {
    pub value: Option<RawTokenValue>,
    #[serde(default)]
    pub external: bool,
    #[serde(default)]
    pub also: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub name: String,
    pub file: String,
    pub group: String,
    pub categories: Vec<String>,
    pub value: Option<RawTokenValue>,
    pub external: bool,
}

impl Token {
    pub fn css_value(&self) -> Option<String> {
        self.value.as_ref().map(|v| match v {
            RawTokenValue::Literal(s) => s.clone(),
            RawTokenValue::LightDark { light, dark } => format!("light-dark({light}, {dark})"),
        })
    }
}

pub fn category_groups(group: &str) -> Vec<String> {
    if group == "versatile-color" {
        [
            "background-color",
            "border-color",
            "text-color",
            "icon-color",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    } else {
        vec![group.to_owned()]
    }
}
