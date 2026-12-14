//! Fabric loader: which Minecraft versions it supports and its launch profile.

use crate::mojang::VersionJson;
use crate::net::Net;
use crate::paths::Paths;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

const META: &str = "https://meta.fabricmc.net/v2";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GameVersion {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Deserialize)]
struct LoaderEntry {
    loader: LoaderInfo,
}

#[derive(Debug, Deserialize)]
struct LoaderInfo {
    version: String,
    stable: bool,
}

/// Every Minecraft version Fabric supports, newest first.
pub async fn game_versions(net: &Net) -> Result<Vec<GameVersion>> {
    net.get_json(&format!("{META}/versions/game")).await
}

pub async fn latest_loader(net: &Net, mc: &str) -> Result<String> {
    let list: Vec<LoaderEntry> = net.get_json(&format!("{META}/versions/loader/{mc}")).await?;
    list.iter()
        .find(|e| e.loader.stable)
        .or(list.first())
        .map(|e| e.loader.version.clone())
        .ok_or_else(|| anyhow!("Fabric doesn't support Minecraft {mc} yet"))
}

/// Fabric's version json (cached on disk so launching works offline).
pub async fn profile_json(net: &Net, paths: &Paths, mc: &str, loader: &str) -> Result<VersionJson> {
    let id = format!("fabric-loader-{loader}-{mc}");
    let path = paths.version_dir(&id).join(format!("{id}.json"));
    if !path.exists() {
        let url = format!("{META}/versions/loader/{mc}/{loader}/profile/json");
        let v: serde_json::Value = net.get_json(&url).await?;
        crate::paths::ensure_parent(&path)?;
        tokio::fs::write(&path, serde_json::to_vec_pretty(&v)?).await?;
    }
    Ok(serde_json::from_slice(&tokio::fs::read(&path).await?)?)
}
