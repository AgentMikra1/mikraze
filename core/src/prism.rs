//! Online play through Prism Launcher.
//!
//! Prism has an approved Microsoft login and an official command line (`--launch`, `--profile`,
//! `--server`). Mikraze gives each profile a matching Prism instance whose game folder is a *link*
//! to the Mikraze profile folder, so mods, settings, worlds and replays are the same files.
//! We read the account names and skins from Prism. Its login tokens are left alone, except one
//! that skinlib.rs borrows for a single skin or cape change you asked for (sent only to Mojang).

use crate::paths::Paths;
use crate::profiles::Profile;
use crate::settings::Settings;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const INSTANCE_PREFIX: &str = "mikraze-";

#[derive(Debug, Clone, Serialize)]
pub struct PrismInfo {
    pub exe: PathBuf,
    pub data_dir: PathBuf,
    pub instances_dir: PathBuf,
    /// Minecraft names of the accounts logged in to Prism.
    pub accounts: Vec<String>,
    /// The account Prism uses by default, if one is set.
    pub default_account: Option<String>,
    /// Name, UUID and skin address of each Prism account (for the account switcher).
    #[serde(default)]
    pub profiles: Vec<PrismProfile>,
}

/// Public profile facts only: name, Minecraft UUID, skin address. Never tokens.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PrismProfile {
    pub name: String,
    pub uuid: String,
    pub skin_url: Option<String>,
    /// Prism's own offline accounts can't join online servers.
    pub offline: bool,
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

fn exe_candidates(custom: &str) -> Vec<PathBuf> {
    let mut v = vec![];
    if !custom.trim().is_empty() {
        v.push(PathBuf::from(custom.trim()));
    }
    if cfg!(windows) {
        if let Some(l) = env_path("LOCALAPPDATA") {
            v.push(l.join("Programs").join("PrismLauncher").join("prismlauncher.exe"));
        }
        for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(p) = env_path(pf) {
                v.push(p.join("PrismLauncher").join("prismlauncher.exe"));
            }
        }
        if let Some(h) = env_path("USERPROFILE") {
            v.push(h.join("scoop").join("apps").join("prismlauncher").join("current").join("prismlauncher.exe"));
        }
    } else if cfg!(target_os = "macos") {
        v.push(PathBuf::from("/Applications/Prism Launcher.app/Contents/MacOS/prismlauncher"));
    } else {
        for dir in std::env::var("PATH").unwrap_or_default().split(':') {
            v.push(Path::new(dir).join("prismlauncher"));
        }
    }
    v
}

fn default_data_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        env_path("APPDATA").map(|a| a.join("PrismLauncher"))
    } else if cfg!(target_os = "macos") {
        env_path("HOME").map(|h| h.join("Library/Application Support/PrismLauncher"))
    } else {
        env_path("HOME").map(|h| h.join(".local/share/PrismLauncher"))
    }
}

/// Finds Prism. Returns None when it isn't installed.
pub fn detect(custom_exe: &str) -> Option<PrismInfo> {
    let exe = exe_candidates(custom_exe).into_iter().find(|p| p.is_file())?;
    // Portable installs keep their data next to the exe.
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let data_dir = if exe_dir.join("portable.txt").exists() { exe_dir } else { default_data_dir()? };
    Some(read_data_dir(exe, data_dir))
}

pub fn read_data_dir(exe: PathBuf, data_dir: PathBuf) -> PrismInfo {
    // prismlauncher.cfg may move the instances folder.
    let mut instances_dir = data_dir.join("instances");
    if let Ok(cfg) = std::fs::read_to_string(data_dir.join("prismlauncher.cfg")) {
        if let Some(v) = cfg.lines().find_map(|l| l.strip_prefix("InstanceDir=")) {
            let p = PathBuf::from(v.trim());
            instances_dir = if p.is_absolute() { p } else { data_dir.join(p) };
        }
    }
    let (profiles, default_account) = read_accounts(&data_dir.join("accounts.json"));
    let accounts = profiles.iter().map(|p| p.name.clone()).collect();
    PrismInfo { exe, data_dir, instances_dir, accounts, default_account, profiles }
}

/// Account names, UUIDs and skin addresses only. Tokens in this file are left alone.
fn read_accounts(file: &Path) -> (Vec<PrismProfile>, Option<String>) {
    let Some(v) = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return (vec![], None);
    };
    let mut names = vec![];
    let mut active = None;
    for a in v["accounts"].as_array().into_iter().flatten() {
        let Some(name) = a["profile"]["name"].as_str().filter(|n| !n.is_empty()) else { continue };
        let uuid = a["profile"]["id"].as_str().unwrap_or_default().replace('-', "").to_lowercase();
        let skin_url = a["profile"]["skin"]["url"].as_str().filter(|u| !u.is_empty()).map(String::from);
        let offline = a["type"].as_str() == Some("Offline");
        names.push(PrismProfile { name: name.to_string(), uuid, skin_url, offline });
        if a["active"].as_bool() == Some(true) {
            active = Some(name.to_string());
        }
    }
    (names, active)
}

pub fn instance_id(profile: &Profile) -> String {
    format!("{INSTANCE_PREFIX}{}", profile.id)
}

/// Creates or updates the Prism instance that mirrors a Mikraze profile.
pub fn sync_instance(info: &PrismInfo, paths: &Paths, profile: &Profile, java: &Path, settings: &Settings) -> Result<String> {
    let id = instance_id(profile);
    let dir = info.instances_dir.join(&id);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;

    // Game folder: a link to the Mikraze profile folder.
    let target = paths.game_dir(&profile.id);
    std::fs::create_dir_all(&target)?;
    link_dir(&target, &dir.join(".minecraft"))?;

    // Version: same Minecraft + Fabric as the Mikraze profile.
    let pack = json!({
        "formatVersion": 1,
        "components": [
            { "uid": "net.minecraft", "version": profile.mc_version, "important": true },
            { "uid": "net.fabricmc.intermediary", "version": profile.mc_version, "dependencyOnly": true },
            { "uid": "net.fabricmc.fabric-loader", "version": profile.loader_version }
        ]
    });
    std::fs::write(dir.join("mmc-pack.json"), serde_json::to_vec_pretty(&pack)?)?;

    // Settings: name, RAM, Mikraze's JVM flags and Mikraze's Java.
    let mut jvm: Vec<String> = crate::launch::jvm_flags(profile.ram_mb);
    jvm.extend(settings.extra_jvm_args.split_whitespace().map(String::from));
    let cfg = format!(
        "[General]\nConfigVersion=1.2\nInstanceType=OneSix\nname=Mikraze · {name}\niconKey=default\n\
         OverrideMemory=true\nMinMemAlloc={min}\nMaxMemAlloc={max}\n\
         OverrideJavaArgs=true\nJvmArgs={jvm}\n\
         OverrideJavaLocation=true\nJavaPath={java}\nAutomaticJava=false\nIgnoreJavaCompatibility=false\n\
         notes=Managed by Mikraze. Change mods and settings in Mikraze. Deleting this instance in Prism only removes the link.\n",
        name = profile.name.replace(['\n', '\r'], " "),
        min = 512.min(profile.ram_mb),
        max = profile.ram_mb,
        jvm = jvm.join(" "),
        java = java.to_string_lossy().replace('\\', "/"),
    );
    // Keep Prism's own playtime counters when we rewrite the file.
    let mut cfg = cfg;
    if let Ok(old) = std::fs::read_to_string(dir.join("instance.cfg")) {
        for line in old.lines() {
            if ["totalTimePlayed=", "lastTimePlayed=", "lastLaunchTime="].iter().any(|k| line.starts_with(k)) {
                cfg.push_str(line.trim_end());
                cfg.push('\n');
            }
        }
    }
    std::fs::write(dir.join("instance.cfg"), cfg)?;
    add_to_group(&info.instances_dir, &id);
    Ok(id)
}

/// Puts Mikraze's instances in their own "Mikraze" group in Prism.
fn add_to_group(instances_dir: &Path, id: &str) {
    let file = instances_dir.join("instgroups.json");
    let mut v: Value = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "formatVersion": "1", "groups": {} }));
    if !v["groups"].is_object() {
        v["groups"] = json!({});
    }
    let group = v["groups"]
        .as_object_mut()
        .unwrap()
        .entry("Mikraze")
        .or_insert_with(|| json!({ "hidden": false, "instances": [] }));
    if !group["instances"].is_array() {
        group["instances"] = json!([]);
    }
    let list = group["instances"].as_array_mut().unwrap();
    if !list.iter().any(|x| x.as_str() == Some(id)) {
        list.push(json!(id));
        let _ = std::fs::write(&file, serde_json::to_vec_pretty(&v).unwrap_or_default());
    }
}

/// Folder link that needs no admin rights (a "junction" on Windows, a symlink elsewhere).
fn link_dir(target: &Path, link: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(link) {
        if is_link(link, &meta) {
            if link_target(link).map(|t| same_path(&t, target)).unwrap_or(false) {
                return Ok(());
            }
            remove_link(link)?;
        } else if meta.is_dir() && std::fs::read_dir(link).map(|mut d| d.next().is_none()).unwrap_or(false) {
            std::fs::remove_dir(link)?;
        } else {
            bail!(
                "{} already has its own game folder. Remove that Prism instance first so Mikraze can link it.",
                link.parent().unwrap_or(link).display()
            );
        }
    }
    #[cfg(windows)]
    junction::create(target, link).with_context(|| format!("linking {}", link.display()))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).with_context(|| format!("linking {}", link.display()))?;
    Ok(())
}

fn is_link(path: &Path, meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        let _ = meta;
        junction::exists(path).unwrap_or(false) || std::fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        meta.file_type().is_symlink()
    }
}

fn link_target(link: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        junction::get_target(link).ok().or_else(|| std::fs::read_link(link).ok())
    }
    #[cfg(not(windows))]
    {
        std::fs::read_link(link).ok()
    }
}

fn remove_link(link: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        // Removing a junction never touches the folder it points to.
        if junction::exists(link).unwrap_or(false) {
            junction::delete(link)?;
            let _ = std::fs::remove_dir(link);
            return Ok(());
        }
        std::fs::remove_dir(link)?;
    }
    #[cfg(not(windows))]
    std::fs::remove_file(link)?;
    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Removes the Prism instance for a profile. The link is removed *before* the folder,
/// so the Mikraze files it points to can never be deleted through it.
pub fn remove_instance(info: &PrismInfo, profile_id: &str) -> Result<()> {
    if profile_id.is_empty() || profile_id.contains(['/', '\\', '.']) {
        bail!("bad profile id");
    }
    let dir = info.instances_dir.join(format!("{INSTANCE_PREFIX}{profile_id}"));
    if !dir.exists() {
        return Ok(());
    }
    let link = dir.join(".minecraft");
    if let Ok(meta) = std::fs::symlink_metadata(&link) {
        if is_link(&link, &meta) {
            remove_link(&link)?;
        } else {
            bail!("{} is not a link; leaving it alone", link.display());
        }
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Starts the instance through Prism. Prism signs in and starts the game.
/// Seconds Prism has counted for this profile's instance (its `totalTimePlayed`).
pub fn played_seconds(info: &PrismInfo, profile: &Profile) -> u64 {
    std::fs::read_to_string(info.instances_dir.join(instance_id(profile)).join("instance.cfg"))
        .ok()
        .and_then(|c| c.lines().find_map(|l| l.strip_prefix("totalTimePlayed=").and_then(|v| v.trim().parse().ok())))
        .unwrap_or(0)
}

/// The Java process running this Prism instance's game, if there is one. Prism starts the game
/// itself, so Mikraze finds it by its command line, which contains the instance folder.
pub fn game_pid(instance_dir: &Path) -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let norm = |s: &str| s.replace('\\', "/").to_lowercase();
    let needle = norm(&instance_dir.to_string_lossy());
    let needle = needle.trim_end_matches('/').to_string();
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always));
    sys.processes().iter().find_map(|(pid, p)| {
        let name = p.name().to_string_lossy().to_lowercase();
        if !name.contains("java") {
            return None;
        }
        let cmd = p.cmd().iter().map(|a| norm(&a.to_string_lossy())).collect::<Vec<_>>().join(" ");
        (cmd.contains(&format!("{needle}/")) || cmd.ends_with(&needle)).then(|| pid.as_u32())
    })
}

/// Is this process still running?
pub fn alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    let p = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[p]), true, ProcessRefreshKind::nothing());
    sys.process(p).is_some()
}

/// Opens Prism's main window, e.g. so you can add another Microsoft account there.
pub fn open(info: &PrismInfo) -> Result<()> {
    std::process::Command::new(&info.exe)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("Couldn't start Prism ({}): {e}", info.exe.display()))?;
    Ok(())
}

pub fn launch(info: &PrismInfo, instance: &str, account: Option<&str>, server: Option<&str>) -> Result<()> {
    let mut cmd = std::process::Command::new(&info.exe);
    cmd.arg("--launch").arg(instance);
    if let Some(a) = account.filter(|a| !a.is_empty()) {
        cmd.arg("--profile").arg(a);
    }
    if let Some(s) = server.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.arg("--server").arg(s);
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd.spawn().map_err(|e| anyhow!("Couldn't start Prism ({}): {e}", info.exe.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_linked_instance_and_removes_it_safely() {
        let tmp = std::env::temp_dir().join(format!("mikraze-prism-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let data = tmp.join("PrismLauncher");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("prismlauncher.cfg"), "[General]\nInstanceDir=inst\n").unwrap();
        std::fs::write(
            data.join("accounts.json"),
            r#"{"formatVersion":3,"accounts":[{"type":"MSA","profile":{"id":"0F3A6C1D-0000-4000-8000-00000000ABCD","name":"Mikra","skin":{"url":"http://textures.minecraft.net/texture/abc"}},"active":true},{"type":"Offline","profile":{"name":"Alt"}}]}"#,
        )
        .unwrap();
        let info = read_data_dir(tmp.join("prism.exe"), data.clone());
        assert_eq!(info.instances_dir, data.join("inst"));
        assert_eq!(info.accounts, vec!["Mikra", "Alt"]);
        assert_eq!(info.profiles[0].uuid, "0f3a6c1d00004000800000000000abcd");
        assert_eq!(info.profiles[0].skin_url.as_deref(), Some("http://textures.minecraft.net/texture/abc"));
        assert_eq!(info.profiles[1].skin_url, None);
        assert!(!info.profiles[0].offline && info.profiles[1].offline);
        assert_eq!(info.default_account.as_deref(), Some("Mikra"));

        let paths = Paths::new(tmp.join("mikraze"));
        let p = Profile::new("PvP", "1.21.11", "0.17.3", crate::profiles::Renderer::Auto, 6144);
        std::fs::create_dir_all(paths.game_dir(&p.id).join("saves/World")).unwrap();
        std::fs::write(paths.game_dir(&p.id).join("options.txt"), "fov:0.5").unwrap();

        let id = sync_instance(&info, &paths, &p, Path::new("C:/java/bin/javaw.exe"), &Settings::default()).unwrap();
        let inst = info.instances_dir.join(&id);
        assert_eq!(std::fs::read_to_string(inst.join(".minecraft/options.txt")).unwrap(), "fov:0.5");
        let cfg = std::fs::read_to_string(inst.join("instance.cfg")).unwrap();
        // Prism's playtime survives a re-sync.
        std::fs::write(inst.join("instance.cfg"), format!("{cfg}totalTimePlayed=3725\nlastTimePlayed=60\n")).unwrap();
        sync_instance(&info, &paths, &p, Path::new("C:/java/bin/javaw.exe"), &Settings::default()).unwrap();
        assert_eq!(played_seconds(&info, &p), 3725);
        let cfg = std::fs::read_to_string(inst.join("instance.cfg")).unwrap();
        assert_eq!(cfg.matches("totalTimePlayed=").count(), 1);
        assert!(cfg.contains("MaxMemAlloc=6144") && cfg.contains("JavaPath=C:/java/bin/javaw.exe") && cfg.contains("UseG1GC"));
        let pack: Value = serde_json::from_slice(&std::fs::read(inst.join("mmc-pack.json")).unwrap()).unwrap();
        assert_eq!(pack["components"][2]["version"], "0.17.3");
        let groups: Value = serde_json::from_slice(&std::fs::read(info.instances_dir.join("instgroups.json")).unwrap()).unwrap();
        assert_eq!(groups["groups"]["Mikraze"]["instances"][0], id.as_str());

        // Syncing again is fine (link already correct).
        sync_instance(&info, &paths, &p, Path::new("C:/java/bin/javaw.exe"), &Settings::default()).unwrap();

        // Removing the Prism instance must leave the Mikraze files alone.
        remove_instance(&info, &p.id).unwrap();
        assert!(!inst.exists());
        assert!(paths.game_dir(&p.id).join("saves/World").exists());
        assert!(paths.game_dir(&p.id).join("options.txt").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn refuses_to_replace_a_real_game_folder() {
        let tmp = std::env::temp_dir().join(format!("mikraze-prism2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("link/sub")).unwrap();
        std::fs::create_dir_all(tmp.join("target")).unwrap();
        assert!(link_dir(&tmp.join("target"), &tmp.join("link")).is_err());
        assert!(tmp.join("link/sub").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
