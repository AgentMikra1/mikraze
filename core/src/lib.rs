//! Mikraze engine. Everything that isn't UI lives here so it can be tested without a window.

pub mod activation;
pub mod auth;
pub mod compat;
pub mod cosmetics;
pub mod crash;
pub mod fabric;
pub mod health;
pub mod hud;
pub mod import;
pub mod launch;
pub mod modrinth;
pub mod mojang;
pub mod net;
pub mod paths;
pub mod pcinfo;
pub mod perf;
pub mod playtime;
pub mod prism;
pub mod profiles;
pub mod replays;
pub mod settings;
pub mod share;
pub mod skinlib;
pub mod skins;
pub mod vulkan;

use serde::Serialize;
use std::sync::Arc;

/// Progress update sent to the UI while something long-running happens.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub done: u64,
    pub total: u64,
}

pub type Reporter = Arc<dyn Fn(Progress) + Send + Sync>;

pub fn report(r: &Reporter, stage: &str, done: u64, total: u64) {
    r(Progress { stage: stage.to_string(), done, total });
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
