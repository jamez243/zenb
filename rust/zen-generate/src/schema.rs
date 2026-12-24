// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurferConfig {
    pub app_id: String,
    pub binary_name: String,
    pub update_hostname: String,
    pub version: VersionInfo,
    pub brands: Brands,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub product: String,
    pub version: String,
    pub candidate: String,
    pub candidate_build: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Brands {
    pub release: BrandEntry,
    pub twilight: BrandEntry,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BrandEntry {
    pub release: BrandRelease,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandRelease {
    pub display_version: String,
    pub github: GithubInfo,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubInfo {
    pub repo: String,
}

fn deserialize_scalar_as_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_yaml::Value::deserialize(deserializer)?;
    match value {
        serde_yaml::Value::String(s) => Ok(s),
        serde_yaml::Value::Bool(b) => Ok(b.to_string()),
        serde_yaml::Value::Number(n) => Ok(n.to_string()),
        serde_yaml::Value::Null => Ok(String::new()),
        other => Err(serde::de::Error::custom(format!(
            "unsupported preference value: {other:?}"
        ))),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Preference {
    pub name: String,
    #[serde(deserialize_with = "deserialize_scalar_as_string")]
    pub value: String,
    pub r#type: Option<String>,
    pub condition: Option<String>,
    pub hidden: Option<bool>,
    pub cpptype: Option<String>,
    pub mirror: Option<String>,
    pub locked: Option<bool>,
    pub sticky: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SiteSearchDump {
    pub sites: Vec<RawSiteSearchEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSiteSearchEntry {
    pub id: String,
    pub name: String,
    pub domains: Vec<String>,
    pub keywords: Vec<String>,
    pub search_url: String,
    pub color: String,
}
