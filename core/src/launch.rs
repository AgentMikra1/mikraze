//! Installs whatever a profile is missing and starts the game.

use crate::auth::{Account, AccountKind};
use crate::mojang::{self, VersionJson};
use crate::net::{DlItem, Net};
use crate::paths::Paths;
use crate::profiles::{self, Profile};
use crate::settings::Settings;
use crate::{report, Reporter};
use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::process::{Child, Command};

/// Tuned for a game client: short GC pauses so you don't get frame-time spikes.
pub const CLIENT_JVM_FLAGS: &[&str] = &[
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:+DisableExplicitGC",
    "-XX:+ParallelRefProcEnabled",
];

/// The JVM flags for a heap of `ram_mb`: G1 region size grows with the heap (small PCs get
/// smaller regions so less memory is wasted).
pub fn jvm_flags(ram_mb: u32) -> Vec<String> {
    let mut v: Vec<String> = CLIENT_JVM_FLAGS.iter().map(|s| s.to_string()).collect();
    v.push(format!("-XX:G1HeapRegionSize={}M", crate::pcinfo::gc_region_mb(ram_mb)));
    v
}

pub enum Output {
    /// Pipe stdout/stderr back so the launcher can show the log.
    Piped,
    /// Write the log to a file (used when the launcher closes after starting the game).
    File(PathBuf),
}

/// Downloads everything needed (skipping what's already there) and returns the full command line.
pub async fn prepare(
    net: &Net,
    paths: &Paths,
    profile: &Profile,
    account: &Account,
    settings: &Settings,
    reporter: &Reporter,
) -> Result<(PathBuf, Vec<String>)> {
    report(reporter, "Reading version info", 0, 1);
    let vanilla = mojang::vanilla_version(net, paths, &profile.mc_version).await?;
    let fabric = crate::fabric::profile_json(net, paths, &profile.mc_version, &profile.loader_version).await?;
    let v = mojang::merge(fabric, vanilla.clone());

    // Game jar + libraries.
    let mut items: Vec<DlItem> = vec![];
    let client = vanilla
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .ok_or_else(|| anyhow!("no client jar for {}", profile.mc_version))?;
    let client_jar = paths.version_dir(&vanilla.id).join(format!("{}.jar", vanilla.id));
    items.push(DlItem { url: client.url.clone(), path: client_jar.clone(), sha1: client.sha1.clone(), executable: false });
    let libs = mojang::plan_libraries(&v, paths)?;
    items.extend(libs.downloads.iter().cloned());

    let mut log_config: Option<(String, PathBuf)> = None;
    if let Some(lc) = v.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let p = paths.assets().join("log_configs").join(&lc.file.id);
        items.push(DlItem { url: lc.file.url.clone(), path: p.clone(), sha1: lc.file.sha1.clone(), executable: false });
        log_config = Some((lc.argument.clone(), p));
    }
    let r = reporter.clone();
    net.download_all(items, move |d, t| report(&r, "Downloading game files", d, t)).await?;

    report(reporter, "Checking assets", 0, 1);
    let assets = mojang::plan_assets(net, &v, paths).await?;
    let r = reporter.clone();
    net.download_all(assets, move |d, t| report(&r, "Downloading sounds & textures", d, t)).await?;

    // Java.
    let java = if !settings.java_override.trim().is_empty() {
        PathBuf::from(settings.java_override.trim())
    } else {
        let component = v.java_version.as_ref().map(|j| j.component.clone()).unwrap_or_else(|| "jre-legacy".into());
        let r = reporter.clone();
        mojang::ensure_java(net, paths, &component, move |d, t| report(&r, "Downloading Java", d, t)).await?
    };

    report(reporter, "Unpacking natives", 0, 1);
    let natives = paths.natives(&profile.id);
    {
        let jars = libs.native_jars.clone();
        let dest = natives.clone();
        tokio::task::spawn_blocking(move || mojang::extract_natives(&jars, &dest)).await??;
    }

    let mut classpath = libs.classpath.clone();
    classpath.push(client_jar);
    let args = build_args(&v, paths, profile, account, settings, &classpath, &natives, log_config)?;
    Ok((java, args))
}

/// Makes sure the right Java for this profile is installed and returns it (used for Prism too).
pub async fn java_for(net: &Net, paths: &Paths, profile: &Profile, settings: &Settings, reporter: &Reporter) -> Result<PathBuf> {
    if !settings.java_override.trim().is_empty() {
        return Ok(PathBuf::from(settings.java_override.trim()));
    }
    let vanilla = mojang::vanilla_version(net, paths, &profile.mc_version).await?;
    let component = vanilla.java_version.as_ref().map(|j| j.component.clone()).unwrap_or_else(|| "jre-legacy".into());
    let r = reporter.clone();
    mojang::ensure_java(net, paths, &component, move |d, t| report(&r, "Downloading Java", d, t)).await
}

#[allow(clippy::too_many_arguments)]
fn build_args(
    v: &VersionJson,
    paths: &Paths,
    profile: &Profile,
    account: &Account,
    settings: &Settings,
    classpath: &[PathBuf],
    natives: &std::path::Path,
    log_config: Option<(String, PathBuf)>,
) -> Result<Vec<String>> {
    let game_dir = paths.game_dir(&profile.id);
    let cp: Vec<String> = classpath.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let (token, user_type) = match account.kind {
        AccountKind::Microsoft => (account.access_token.clone(), "msa"),
        AccountKind::Offline => ("0".to_string(), "legacy"),
    };
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", account.name.clone()),
        ("version_name", v.id.clone()),
        ("game_directory", game_dir.to_string_lossy().into_owned()),
        ("assets_root", paths.assets().to_string_lossy().into_owned()),
        ("game_assets", paths.assets().to_string_lossy().into_owned()),
        ("assets_index_name", v.asset_index.as_ref().map(|a| a.id.clone()).unwrap_or_default()),
        ("auth_uuid", account.uuid.clone()),
        ("auth_access_token", token.clone()),
        ("auth_session", token),
        ("clientid", String::new()),
        ("auth_xuid", String::new()),
        ("user_type", user_type.to_string()),
        ("user_properties", "{}".to_string()),
        ("version_type", "Mikraze".to_string()),
        ("natives_directory", natives.to_string_lossy().into_owned()),
        ("launcher_name", "mikraze".to_string()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_string()),
        ("classpath", cp.join(mojang::classpath_separator())),
        ("classpath_separator", mojang::classpath_separator().to_string()),
        ("library_directory", paths.libraries().to_string_lossy().into_owned()),
    ]);
    let args = v.arguments.clone().unwrap_or_default();

    let mut out: Vec<String> = vec![format!("-Xms{}M", 512.min(profile.ram_mb)), format!("-Xmx{}M", profile.ram_mb)];
    out.extend(jvm_flags(profile.ram_mb));
    out.extend(settings.extra_jvm_args.split_whitespace().map(String::from));
    out.extend(expand(&args.jvm, &vars));
    if let Some((arg, path)) = log_config {
        out.push(arg.replace("${path}", &path.to_string_lossy()));
    }
    out.push(v.main_class.clone().ok_or_else(|| anyhow!("no main class"))?);
    out.extend(expand(&args.game, &vars));
    // Quick Play (1.20+): join a server as soon as the game opens.
    let server = profile.join_server.trim();
    if !server.is_empty() && !out.iter().any(|a| a.starts_with("--quickPlay")) {
        out.push("--quickPlayMultiplayer".into());
        out.push(server.to_string());
    }
    Ok(out)
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

/// Turns Mojang's argument list (plain strings and rule-guarded objects) into real arguments.
fn expand(list: &[Value], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = vec![];
    for item in list {
        match item {
            Value::String(s) => out.push(substitute(s, vars)),
            Value::Object(o) => {
                let rules: Option<Vec<mojang::Rule>> = o.get("rules").and_then(|r| serde_json::from_value(r.clone()).ok());
                if !mojang::rules_allow(rules.as_ref()) {
                    continue;
                }
                match o.get("value") {
                    Some(Value::String(s)) => out.push(substitute(s, vars)),
                    Some(Value::Array(a)) => {
                        out.extend(a.iter().filter_map(|x| x.as_str()).map(|s| substitute(s, vars)))
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// Starts Minecraft. The caller owns the returned process.
pub fn spawn(paths: &Paths, profile: &Profile, java: &std::path::Path, args: &[String], output: Output) -> Result<Child> {
    let game_dir = paths.game_dir(&profile.id);
    std::fs::create_dir_all(&game_dir)?;
    let mut cmd = Command::new(java);
    cmd.args(args).current_dir(&game_dir).stdin(Stdio::null());
    match output {
        Output::Piped => {
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        }
        Output::File(path) => {
            crate::paths::ensure_parent(&path)?;
            let f = std::fs::File::create(&path)?;
            cmd.stdout(Stdio::from(f.try_clone()?)).stderr(Stdio::from(f));
        }
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd.spawn().with_context(|| format!("couldn't start {}", java.display()))?;

    let mut p = profile.clone();
    p.last_played = Some(crate::now_secs());
    let _ = profiles::save(paths, &p);
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expands_rules_and_vars() {
        let vars = HashMap::from([("auth_player_name", "Mikra".to_string()), ("classpath", "a;b".to_string())]);
        let list: Vec<Value> = serde_json::from_str(
            r#"["--username","${auth_player_name}",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},
                {"rules":[{"action":"allow","os":{"name":"nope"}}],"value":["-XstartOnFirstThread"]},
                "-cp","${classpath}"]"#,
        )
        .unwrap();
        assert_eq!(expand(&list, &vars), vec!["--username", "Mikra", "-cp", "a;b"]);
    }
}
