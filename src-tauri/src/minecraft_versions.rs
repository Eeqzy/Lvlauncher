use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Debug)]
pub struct Version {
    pub id: String,
    pub type_: String,
    pub url: String,
    pub time: String,
    pub release_time: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct VersionsResponse {
    pub latest: LatestVersions,
    pub versions: Vec<Version>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct LoaderVersion {
    pub id: String,
    pub loader: String,
    pub minecraft_version: String,
    pub url: String,
    pub timestamp: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct LoaderVersionsResponse {
    pub loaders: Vec<String>,
    pub versions: HashMap<String, Vec<LoaderVersion>>,
}