use crate::paths::{ensure_parent, Paths};
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AfterLaunch {
    /// Launcher stays open and shows the game log.
    Keep,
    /// Launcher hides while you play and comes back when the game closes.
    Hide,
    /// Launcher quits completely (lowest RAM use). Game log goes to a file.
    Close,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LaunchMode {
    /// Your own Microsoft login if you have one, else Prism if it's set up, else offline.
    Auto,
    /// Always start through Prism Launcher (online with Prism's account).
    Prism,
    /// Always start the game directly from Mikraze.
    Direct,
}

/// Which kind of account the account switcher picked.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccountSource {
    /// Old behaviour: own Microsoft login, else Prism, else offline.
    #[default]
    Auto,
    /// Play with the Prism account in `prism_account` (online).
    Prism,
    /// Play with Mikraze's own active account (offline or Microsoft).
    Local,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Azure app (client) ID for Microsoft login.
    pub client_id: String,
    pub default_ram_mb: u32,
    pub after_launch: AfterLaunch,
    /// Use your own Java instead of Mojang's bundled one (leave empty normally).
    pub java_override: String,
    /// Extra JVM flags added before the game's own.
    pub extra_jvm_args: String,
    pub launch_mode: LaunchMode,
    /// Path to prismlauncher.exe when it isn't found automatically.
    pub prism_exe: String,
    /// Which Prism account to play with (empty = Prism's default).
    pub prism_account: String,
    /// Set by the account switcher; decides Prism vs direct when `launch_mode` is Auto.
    pub account_source: AccountSource,
    /// Tune new profiles, memory and effects for the PC Mikraze runs on.
    pub adapt_to_pc: bool,
    /// Extra folders with exported replay videos.
    pub video_folders: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            default_ram_mb: 4096,
            after_launch: AfterLaunch::Hide,
            java_override: String::new(),
            extra_jvm_args: String::new(),
            launch_mode: LaunchMode::Auto,
            prism_exe: String::new(),
            prism_account: String::new(),
            account_source: AccountSource::Auto,
            adapt_to_pc: true,
            video_folders: vec![],
        }
    }
}

impl Settings {
    pub fn load(paths: &Paths) -> Self {
        std::fs::read(paths.settings_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, paths: &Paths) -> Result<()> {
        let p = paths.settings_file();
        ensure_parent(&p)?;
        std::fs::write(p, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}
