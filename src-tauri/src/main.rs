// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod media;
mod social;

use mikraze_core::activation;
use mikraze_core::auth::{self, AccountInfo, AccountStore, DeviceCode};
use mikraze_core::launch::{self, Output};
use mikraze_core::modrinth::{self, InstallReport, SearchResult};
use mikraze_core::net::Net;
use mikraze_core::paths::Paths;
use mikraze_core::profiles::{self, ContentKind, Profile, Renderer};
use mikraze_core::prism::{self, PrismInfo};
use mikraze_core::settings::{AccountSource, AfterLaunch, LaunchMode, Settings};
use mikraze_core::import::{self as importer, ImportOptions, ImportReport, Source};
use mikraze_core::replays::{self, Replay};
use mikraze_core::{fabric, perf, skinlib, vulkan, Progress, Reporter};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_updater::UpdaterExt;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncBufReadExt, BufReader};

struct AppState {
    paths: Paths,
    net: Net,
    vulkan: bool,
    /// Installs and edits run one at a time so profile files never get half-written.
    edit_lock: tokio::sync::Mutex<()>,
    running: Mutex<HashSet<String>>,
    /// Last results of scanning other launchers.
    sources: Mutex<Vec<Source>>,
    /// This PC's hardware (read once in the background at start).
    specs: Mutex<Option<mikraze_core::pcinfo::Specs>>,
    /// Serves replay videos to the in-launcher player (127.0.0.1 only).
    media: Arc<media::Media>,
    /// The version that ran before this one (None on a fresh install), for "What's new".
    prev_version: Option<String>,
}

impl AppState {
    fn specs(&self) -> mikraze_core::pcinfo::Specs {
        if let Some(s) = self.specs.lock().unwrap().clone() {
            return s;
        }
        let s = mikraze_core::pcinfo::detect();
        *self.specs.lock().unwrap() = Some(s.clone());
        s
    }
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn reporter(app: &AppHandle, profile_id: &str) -> Reporter {
    let app = app.clone();
    let id = profile_id.to_string();
    Arc::new(move |p: Progress| {
        let _ = app.emit("progress", ProgressEvent { profile_id: id.clone(), progress: p });
    })
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    profile_id: String,
    progress: Progress,
}

#[derive(Clone, Serialize)]
struct LogEvent {
    profile_id: String,
    line: String,
}

#[derive(Clone, Serialize)]
struct GameState {
    profile_id: String,
    running: bool,
    exit_code: Option<i32>,
    /// Prism is opening the game (not in game yet).
    #[serde(default)]
    starting: bool,
}

#[derive(Serialize)]
struct Bootstrap {
    profiles: Vec<Profile>,
    accounts: Vec<AccountInfo>,
    settings: Settings,
    vulkan: bool,
    perf_mods: Vec<(String, String)>,
    data_dir: String,
    prism: Option<PrismInfo>,
    version: String,
    activation: activation::Status,
    /// Seconds played per profile id (Mikraze's count + Prism's).
    playtime: std::collections::HashMap<String, u64>,
    /// A .mkz file Mikraze was opened with (double-clicked in Explorer).
    open_file: Option<String>,
}

/// The first .mkz path in a command line (Explorer passes the double-clicked file).
fn mkz_arg(args: &[String]) -> Option<String> {
    args.iter().skip(1).find(|a| a.to_lowercase().ends_with(".mkz") && std::path::Path::new(a).is_file()).cloned()
}

#[derive(Serialize)]
struct ProfileResult {
    profile: Profile,
    report: InstallReport,
}

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Bootstrap {
    Bootstrap {
        profiles: profiles::list(&state.paths),
        accounts: AccountStore::load(&state.paths).info(),
        settings: Settings::load(&state.paths),
        vulkan: state.vulkan,
        perf_mods: perf::PERF_MODS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        data_dir: state.paths.root.to_string_lossy().into_owned(),
        prism: prism::detect(&Settings::load(&state.paths).prism_exe),
        version: env!("CARGO_PKG_VERSION").to_string(),
        activation: activation::status(&state.paths),
        playtime: playtimes(state.clone()),
        open_file: mkz_arg(&std::env::args().collect::<Vec<_>>()),
    }
}

// ---------------- share profiles (.mkz) ----------------

#[tauri::command]
async fn export_profile(app: AppHandle, state: State<'_, AppState>, id: String, options: mikraze_core::share::ExportOptions) -> Res<Option<mikraze_core::share::ExportSummary>> {
    let profile = profiles::load(&state.paths, &id).map_err(err)?;
    let safe: String = profile.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    let file_name = format!("{}.mkz", if safe.trim().is_empty() { "profile" } else { safe.trim() });
    let a = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        a.dialog().file().set_title("Save shared profile").set_file_name(&file_name).add_filter("Mikraze profile", &["mkz"]).blocking_save_file()
    })
    .await
    .map_err(err)?;
    let Some(mut dest) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    if dest.extension().map(|e| e.to_ascii_lowercase() != "mkz").unwrap_or(true) {
        dest.set_extension("mkz");
    }
    let paths = state.paths.clone();
    let rep = reporter(&app, &format!("export:{id}"));
    let sum = tauri::async_runtime::spawn_blocking(move || mikraze_core::share::export(&paths, &profile, &options, &dest, &rep))
        .await
        .map_err(err)?
        .map_err(err)?;
    Ok(Some(sum))
}

#[tauri::command]
async fn pick_mkz(app: AppHandle) -> Res<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Open a shared profile").add_filter("Mikraze profile", &["mkz"]).blocking_pick_file()
    })
    .await
    .map_err(err)?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

#[tauri::command]
fn preview_mkz(path: String) -> Res<mikraze_core::share::Preview> {
    mikraze_core::share::preview(std::path::Path::new(&path)).map_err(err)
}

#[tauri::command]
async fn import_mkz(app: AppHandle, state: State<'_, AppState>, path: String, name: String) -> Res<ProfileResult> {
    activation::require(&state.paths).map_err(err)?;
    let _guard = state.edit_lock.lock().await;
    let rep = reporter(&app, "import-mkz");
    let (profile, report) = mikraze_core::share::import(&state.net, &state.paths, std::path::Path::new(&path), &name, state.vulkan, &rep)
        .await
        .map_err(err)?;
    Ok(ProfileResult { profile, report })
}

#[tauri::command]
fn playtimes(state: State<'_, AppState>) -> std::collections::HashMap<String, u64> {
    let prism = prism::detect(&Settings::load(&state.paths).prism_exe);
    profiles::list(&state.paths)
        .iter()
        .map(|p| (p.id.clone(), mikraze_core::playtime::total(p, prism.as_ref())))
        .collect()
}

#[tauri::command]
fn prism_status(state: State<'_, AppState>, exe: Option<String>) -> Option<PrismInfo> {
    let exe = exe.unwrap_or_else(|| Settings::load(&state.paths).prism_exe);
    prism::detect(&exe)
}

#[tauri::command]
async fn pick_prism_exe(app: AppHandle) -> Res<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Find prismlauncher.exe").add_filter("Prism Launcher", &["exe"]).blocking_pick_file()
    })
    .await
    .map_err(err)?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

#[tauri::command]
async fn game_versions(state: State<'_, AppState>, snapshots: bool) -> Res<Vec<String>> {
    let list = fabric::game_versions(&state.net).await.map_err(err)?;
    Ok(list.into_iter().filter(|v| snapshots || v.stable).map(|v| v.version).collect())
}

#[tauri::command]
async fn create_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    mc_version: String,
    renderer: Renderer,
    ram_mb: u32,
) -> Res<ProfileResult> {
    activation::require(&state.paths).map_err(err)?;
    let _guard = state.edit_lock.lock().await;
    let name = if name.trim().is_empty() { mc_version.clone() } else { name };
    let loader = fabric::latest_loader(&state.net, &mc_version).await.map_err(err)?;
    let mut profile = Profile::new(&name, &mc_version, &loader, renderer, ram_mb.clamp(1024, 32768));
    profiles::save(&state.paths, &profile).map_err(err)?;
    let rep = reporter(&app, &profile.id);
    let report = perf::apply(&state.net, &state.paths, &mut profile, renderer.uses_vulkan(state.vulkan), &rep)
        .await
        .map_err(err)?;
    // Video settings that suit this PC, for a brand-new profile.
    if Settings::load(&state.paths).adapt_to_pc {
        let opts = state.paths.game_dir(&profile.id).join("options.txt");
        if !opts.exists() {
            let _ = mikraze_core::pcinfo::apply_video(&opts, &mikraze_core::pcinfo::recommend(&state.specs()).video);
        }
    }
    Ok(ProfileResult { profile, report })
}

// ---------------- what's new ----------------

const SEEN_FILE: &str = "version-seen.txt";

/// Which Mikraze version ran here before this one. New versions write it down; for older ones
/// (they didn't), it's worked out from files they left behind. None = a fresh install.
fn previous_version(root: &std::path::Path) -> Option<String> {
    let read = |f: &str| std::fs::read_to_string(root.join(f)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(v) = read(SEEN_FILE) {
        return Some(v);
    }
    // 0.8.1+ on Windows wrote the version it ran as into this file (before it's updated below).
    if let Some(v) = read("icon-refreshed-for.txt") {
        return Some(v);
    }
    let settings = std::fs::read_to_string(root.join("settings.json")).unwrap_or_default();
    let has_profiles = std::fs::read_dir(root.join("instances")).map(|mut d| d.next().is_some()).unwrap_or(false);
    if settings.is_empty() && !has_profiles {
        return None; // brand-new install
    }
    // Settings keys appear once a version that knows them has saved the settings.
    let markers = [("video_folders", "0.9.5"), ("adapt_to_pc", "0.9.0"), ("account_source", "0.8.0")];
    for (key, v) in markers {
        if settings.contains(&format!("\"{key}\"")) {
            return Some(v.into());
        }
    }
    // In-app updates exist since 0.6.0; invite codes (and most testers) since 0.7.0.
    Some("0.7.0".into())
}

#[derive(Serialize)]
struct WhatsNew {
    current: String,
    previous: Option<String>,
}

#[tauri::command]
fn whats_new(state: State<'_, AppState>) -> WhatsNew {
    WhatsNew { current: env!("CARGO_PKG_VERSION").into(), previous: state.prev_version.clone() }
}

/// "What's new" was shown for this version.
#[tauri::command]
fn whats_new_seen(state: State<'_, AppState>) -> Res<()> {
    std::fs::write(state.paths.root.join(SEEN_FILE), env!("CARGO_PKG_VERSION")).map_err(err)
}

// ---------------- this PC ----------------

#[derive(Serialize)]
struct PcInfo {
    specs: mikraze_core::pcinfo::Specs,
    recommend: mikraze_core::pcinfo::Recommend,
    tier_label: &'static str,
    vulkan: bool,
}

#[tauri::command]
async fn pc_info(state: State<'_, AppState>) -> Res<PcInfo> {
    let specs = state.specs();
    Ok(PcInfo {
        recommend: mikraze_core::pcinfo::recommend(&specs),
        tier_label: specs.tier.label(),
        vulkan: state.vulkan,
        specs,
    })
}

/// "Tune all profiles for this PC": memory for each profile's mod count + video settings.
#[tauri::command]
async fn tune_profiles(state: State<'_, AppState>, ids: Vec<String>) -> Res<Vec<Profile>> {
    let _guard = state.edit_lock.lock().await;
    let specs = state.specs();
    let rec = mikraze_core::pcinfo::recommend(&specs);
    let mut out = vec![];
    for mut p in profiles::list(&state.paths) {
        if !ids.is_empty() && !ids.contains(&p.id) {
            continue;
        }
        let mods = p.content.iter().filter(|c| c.kind == ContentKind::Mod && c.enabled).count();
        p.ram_mb = mikraze_core::pcinfo::ram_for(&specs, mods);
        profiles::save(&state.paths, &p).map_err(err)?;
        mikraze_core::pcinfo::apply_video(&state.paths.game_dir(&p.id).join("options.txt"), &rec.video).map_err(err)?;
        out.push(p);
    }
    Ok(out)
}

// ---------------- mod check ----------------

async fn full_health(state: &AppState, profile: &Profile) -> mikraze_core::health::Report {
    let mut r = mikraze_core::health::check(&state.net, &state.paths, profile).await;
    if Settings::load(&state.paths).adapt_to_pc {
        if let Some(i) = mikraze_core::health::memory_issue(profile, &state.specs(), r.mods) {
            r.issues.push(i);
        }
    }
    r
}

#[tauri::command]
async fn mod_health(state: State<'_, AppState>, id: String) -> Res<mikraze_core::health::Report> {
    let profile = profiles::load(&state.paths, &id).map_err(err)?;
    Ok(full_health(&state, &profile).await)
}

#[derive(Serialize)]
struct FixResult {
    fix: mikraze_core::health::FixReport,
    health: mikraze_core::health::Report,
    profile: Profile,
}

/// Fixes problems: `all` = every problem (memory included); otherwise only the picked `issues`
/// ("memory" or mod issue ids). `updates`: mod files to update.
#[tauri::command]
async fn fix_mods(state: State<'_, AppState>, id: String, all: bool, issues: Vec<String>, updates: Vec<String>) -> Res<FixResult> {
    activation::require(&state.paths).map_err(err)?;
    if state.running.lock().unwrap().contains(&id) {
        return Err("Close Minecraft first: mods can't be changed while the game is running.".into());
    }
    let _guard = state.edit_lock.lock().await;
    let mut profile = profiles::load(&state.paths, &id).map_err(err)?;
    let mut done = vec![];
    // Memory is fixed here (it depends on this PC, not on the mods).
    if all || issues.iter().any(|i| i == "memory") {
        let before = full_health(&state, &profile).await;
        if let Some(mikraze_core::health::Issue { fix: mikraze_core::health::Fix::Memory { mb }, .. }) = before.issues.iter().find(|i| i.id == "memory").cloned() {
            profile.ram_mb = mb;
            profiles::save(&state.paths, &profile).map_err(err)?;
            done.push(format!("Memory → {:.1} GB", mb as f64 / 1024.0));
        }
    }
    let mod_issues: Vec<String> = issues.into_iter().filter(|i| i != "memory").collect();
    let mut fix = mikraze_core::health::fix(&state.net, &state.paths, &mut profile, if all { None } else { Some(&mod_issues) }, &updates).await;
    fix.done.splice(0..0, done);
    let health = full_health(&state, &profile).await;
    Ok(FixResult { fix, health, profile })
}

#[tauri::command]
fn get_profile(state: State<'_, AppState>, id: String) -> Res<Profile> {
    profiles::load(&state.paths, &id).map_err(err)
}

#[tauri::command]
async fn update_profile(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    ram_mb: Option<u32>,
    renderer: Option<Renderer>,
    join_server: Option<String>,
) -> Res<ProfileResult> {
    let _guard = state.edit_lock.lock().await;
    let mut p = profiles::load(&state.paths, &id).map_err(err)?;
    if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
        p.name = n.trim().to_string();
    }
    if let Some(r) = ram_mb {
        p.ram_mb = r.clamp(1024, 32768);
    }
    if let Some(s) = join_server {
        p.join_server = s.trim().to_string();
    }
    let mut report = InstallReport::default();
    if let Some(r) = renderer {
        p.renderer = r;
        p.renderer_before_shaders = None; // your own choice wins
        profiles::save(&state.paths, &p).map_err(err)?;
        report = perf::sync_renderer(&state.net, &state.paths, &mut p, r.uses_vulkan(state.vulkan))
            .await
            .map_err(err)?;
    }
    profiles::save(&state.paths, &p).map_err(err)?;
    Ok(ProfileResult { profile: p, report })
}

#[tauri::command]
async fn reapply_perf(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<ProfileResult> {
    let _guard = state.edit_lock.lock().await;
    let mut p = profiles::load(&state.paths, &id).map_err(err)?;
    p.hud_opt_out = false; // "Re-check boosts" also brings the HUD back if it was removed
    p.fabric_api_opt_out = false; // ...and Fabric API
    let rep = reporter(&app, &id);
    let use_vk = p.renderer.uses_vulkan(state.vulkan);
    let report = perf::apply(&state.net, &state.paths, &mut p, use_vk, &rep).await.map_err(err)?;
    Ok(ProfileResult { profile: p, report })
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, id: String) -> Res<()> {
    if state.running.lock().unwrap().contains(&id) {
        return Err("Close the game first.".into());
    }
    if let Some(info) = prism::detect(&Settings::load(&state.paths).prism_exe) {
        // Remove the linked Prism instance first (only the link, never the files it points to).
        let _ = prism::remove_instance(&info, &id);
    }
    profiles::delete(&state.paths, &id).map_err(err)
}

#[tauri::command]
async fn search(
    state: State<'_, AppState>,
    profile_id: String,
    kind: ContentKind,
    query: String,
    offset: u64,
    category: Option<String>,
) -> Res<SearchResult> {
    let p = profiles::load(&state.paths, &profile_id).map_err(err)?;
    modrinth::search(&state.net, kind, &query, &p.mc_version, offset, category.as_deref()).await.map_err(err)
}

/// After shaders change: moves the profile to OpenGL (or back) and swaps the Vulkan mod to match.
/// Adds a note to the report so the launcher can say what happened.
async fn shader_sync(state: &AppState, p: &mut Profile, report: &mut InstallReport) {
    let Some(sw) = profiles::shader_renderer(p, state.vulkan) else { return };
    let _ = profiles::save(&state.paths, p);
    let use_vk = p.renderer.uses_vulkan(state.vulkan);
    if let Ok(r) = perf::sync_renderer(&state.net, &state.paths, p, use_vk).await {
        report.skipped.extend(r.skipped);
    }
    report.notes.push(match sw {
        profiles::ShaderSwitch::ToOpenGl => "Switched this profile to OpenGL, because shaders don't work with Vulkan yet.".into(),
        profiles::ShaderSwitch::Back => "No shaders are on any more, so this profile is back on Vulkan.".into(),
    });
}

#[tauri::command]
async fn install(state: State<'_, AppState>, profile_id: String, project_id: String, kind: ContentKind) -> Res<ProfileResult> {
    let _guard = state.edit_lock.lock().await;
    let mut p = profiles::load(&state.paths, &profile_id).map_err(err)?;
    let mut report = modrinth::install(&state.net, &state.paths, &mut p, &project_id, kind, false)
        .await
        .map_err(err)?;
    if kind == ContentKind::Shader {
        let iris = modrinth::ensure_iris(&state.net, &state.paths, &mut p).await;
        report.installed.extend(iris.installed);
        report.skipped.extend(iris.skipped);
        shader_sync(&state, &mut p, &mut report).await;
    }
    Ok(ProfileResult { profile: p, report })
}

#[tauri::command]
async fn set_enabled(state: State<'_, AppState>, profile_id: String, project_id: String, enabled: bool) -> Res<ProfileResult> {
    let _guard = state.edit_lock.lock().await;
    let mut p = profiles::load(&state.paths, &profile_id).map_err(err)?;
    profiles::set_enabled(&state.paths, &mut p, &project_id, enabled).map_err(err)?;
    let mut report = InstallReport::default();
    shader_sync(&state, &mut p, &mut report).await;
    Ok(ProfileResult { profile: p, report })
}

#[tauri::command]
async fn remove_content(state: State<'_, AppState>, profile_id: String, project_id: String) -> Res<ProfileResult> {
    let _guard = state.edit_lock.lock().await;
    let mut p = profiles::load(&state.paths, &profile_id).map_err(err)?;
    profiles::remove_content(&state.paths, &mut p, &project_id).map_err(err)?;
    let mut report = InstallReport::default();
    shader_sync(&state, &mut p, &mut report).await;
    Ok(ProfileResult { profile: p, report })
}

/// Sub-folders the profile page can open directly.
const OPENABLE: &[&str] = &["mods", "resourcepacks", "shaderpacks", "saves", "screenshots", "replay_recordings", "flashback", "config", "logs", "crash-reports"];

#[tauri::command]
fn open_folder(app: AppHandle, state: State<'_, AppState>, profile_id: String, sub: Option<String>) -> Res<()> {
    if profile_id.is_empty() || profile_id.contains(['/', '\\', '.']) {
        return Err("bad profile".into());
    }
    let mut dir = state.paths.game_dir(&profile_id);
    if let Some(sub) = sub.filter(|s| !s.is_empty()) {
        if !OPENABLE.contains(&sub.as_str()) {
            return Err("unknown folder".into());
        }
        dir = dir.join(&sub);
        if sub == "flashback" {
            dir = dir.join("replays");
        }
    }
    std::fs::create_dir_all(&dir).map_err(err)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(err)
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Res<()> {
    settings.save(&state.paths).map_err(err)
}

#[tauri::command]
fn add_offline(state: State<'_, AppState>, name: String) -> Res<Vec<AccountInfo>> {
    let mut store = AccountStore::load(&state.paths);
    store.upsert(auth::offline_account(&name).map_err(err)?);
    store.save(&state.paths).map_err(err)?;
    Ok(store.info())
}

#[tauri::command]
async fn login_start(app: AppHandle, state: State<'_, AppState>) -> Res<DeviceCode> {
    let settings = Settings::load(&state.paths);
    let code = auth::start_device_login(&state.net, &settings.client_id).await.map_err(err)?;
    let _ = app.opener().open_url(&code.verification_uri, None::<&str>);
    Ok(code)
}

#[tauri::command]
async fn login_finish(state: State<'_, AppState>, code: DeviceCode) -> Res<Vec<AccountInfo>> {
    let settings = Settings::load(&state.paths);
    let account = auth::finish_device_login(&state.net, &settings.client_id, &code).await.map_err(err)?;
    let mut store = AccountStore::load(&state.paths);
    store.upsert(account);
    store.save(&state.paths).map_err(err)?;
    Ok(store.info())
}

#[tauri::command]
fn set_active_account(state: State<'_, AppState>, uuid: String) -> Res<Vec<AccountInfo>> {
    let mut store = AccountStore::load(&state.paths);
    if store.accounts.iter().any(|a| a.uuid == uuid) {
        store.active = Some(uuid);
    }
    store.save(&state.paths).map_err(err)?;
    Ok(store.info())
}

#[derive(Serialize)]
struct AccountsState {
    accounts: Vec<AccountInfo>,
    settings: Settings,
    prism: Option<PrismInfo>,
}

/// Who the launcher plays as right now (same choice as Play makes): (uuid without dashes, name).
fn current_identity(paths: &Paths) -> Option<(String, String)> {
    let settings = Settings::load(paths);
    let store = AccountStore::load(paths);
    let has_own_msa = store.active_account().map(|a| a.kind == auth::AccountKind::Microsoft).unwrap_or(false);
    let prism_info = prism::detect(&settings.prism_exe);
    let use_prism = match settings.launch_mode {
        LaunchMode::Prism => true,
        LaunchMode::Direct => false,
        LaunchMode::Auto => match settings.account_source {
            AccountSource::Prism => true,
            AccountSource::Local => false,
            AccountSource::Auto => !has_own_msa && prism_info.as_ref().map(|p| !p.accounts.is_empty()).unwrap_or(false),
        },
    };
    let clean = |u: &str| u.replace('-', "").to_lowercase();
    if use_prism {
        let p = prism_info?;
        let name = if p.accounts.iter().any(|a| a == &settings.prism_account) {
            settings.prism_account.clone()
        } else {
            p.default_account.clone().or_else(|| p.accounts.first().cloned())?
        };
        let prof = p.profiles.iter().find(|x| x.name == name)?;
        return Some((clean(&prof.uuid), prof.name.clone()));
    }
    let a = store.active_account()?;
    Some((clean(&a.uuid), a.name.clone()))
}

async fn social_login(app: &AppHandle) -> Result<social::Login, String> {
    let st = app.state::<AppState>();
    let (uuid, name) = current_identity(&st.paths).ok_or("Add or pick an account (top right) to use Friends.")?;
    if uuid.len() != 32 {
        return Err("This account has no Minecraft ID yet. Pick another account.".into());
    }
    // Testing against `wrangler dev`.
    if let (Ok(server), Ok(token)) = (std::env::var("MIKRAZE_TEST_SOCIAL"), std::env::var("MIKRAZE_TEST_SOCIAL_TOKEN")) {
        return Ok(social::Login { uuid, name, token, server });
    }
    let token = mikraze_core::cosmetics::token(&st.paths, &st.net)
        .await
        .ok_or("Friends need a Mikraze code on this PC (or the owner key).")?;
    Ok(social::Login { uuid, name, token, server: activation::SERVER.to_string() })
}

#[tauri::command]
fn social_status(social: State<'_, Arc<social::Social>>) -> social::Status {
    social.status()
}

#[tauri::command]
fn social_send(social: State<'_, Arc<social::Social>>, msg: serde_json::Value) -> Res<bool> {
    Ok(social.send(msg.to_string()))
}

/// Links in friends' messages open in the browser (web links only).
#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Res<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 2000 {
        return Err("Only web links open.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(err)
}

#[tauri::command]
fn social_reconnect(social: State<'_, Arc<social::Social>>) {
    social.reconnect();
}

#[derive(Serialize)]
struct FriendSkin {
    uuid: String,
    skin: Option<mikraze_core::skins::Skin>,
}

/// Skin heads for friends (cached; offline accounts get their default skin).
#[tauri::command]
async fn friend_skins(state: State<'_, AppState>, uuids: Vec<String>) -> Res<Vec<FriendSkin>> {
    use mikraze_core::skins;
    let mut out = vec![];
    for u in uuids.into_iter().take(250) {
        if u.len() != 32 || !u.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let skin = match skins::online_skin(&state.net, &state.paths, &u, None).await {
            Ok(s) => Some(s),
            Err(_) => skins::default_skin(&state.paths, &u),
        };
        out.push(FriendSkin { uuid: u, skin });
    }
    Ok(out)
}

/// The account switcher: pick a Prism account (online) or one of Mikraze's own (offline/Microsoft).
#[tauri::command]
fn select_account(state: State<'_, AppState>, source: String, id: String) -> Res<AccountsState> {
    let mut settings = Settings::load(&state.paths);
    let prism = prism::detect(&settings.prism_exe);
    match source.as_str() {
        "prism" => {
            let p = prism.as_ref().ok_or("Prism Launcher wasn't found.")?;
            if !p.accounts.iter().any(|a| a == &id) {
                return Err("That Prism account isn't logged in any more. Reopen the menu.".into());
            }
            settings.prism_account = id;
            settings.account_source = AccountSource::Prism;
        }
        "local" => {
            let mut store = AccountStore::load(&state.paths);
            if !store.accounts.iter().any(|a| a.uuid == id) {
                return Err("That account was removed.".into());
            }
            store.active = Some(id);
            store.save(&state.paths).map_err(err)?;
            settings.account_source = AccountSource::Local;
        }
        _ => return Err("Unknown account type".into()),
    }
    // The switcher decides from now on, not the "always Prism / always direct" setting.
    settings.launch_mode = LaunchMode::Auto;
    settings.save(&state.paths).map_err(err)?;
    Ok(AccountsState { accounts: AccountStore::load(&state.paths).info(), settings, prism })
}

/// "Add online account": opens Prism so you can sign in to Microsoft there (Mikraze has no
/// Microsoft login of its own). Returns false when Prism isn't installed.
#[tauri::command]
fn open_prism_accounts(app: AppHandle, state: State<'_, AppState>) -> Res<bool> {
    let settings = Settings::load(&state.paths);
    match prism::detect(&settings.prism_exe) {
        Some(info) => {
            prism::open(&info).map_err(err)?;
            Ok(true)
        }
        None => {
            use tauri_plugin_opener::OpenerExt;
            let _ = app.opener().open_url("https://prismlauncher.org/download/", None::<&str>);
            Ok(false)
        }
    }
}

#[derive(Serialize)]
struct SkinEntry {
    /// "local:<uuid>" or "prism:<name>"
    key: String,
    skin: Option<mikraze_core::skins::Skin>,
}

/// Skins for every account in the switcher (cached, works offline).
#[tauri::command]
async fn account_skins(state: State<'_, AppState>) -> Res<Vec<SkinEntry>> {
    use mikraze_core::skins;
    let settings = Settings::load(&state.paths);
    let mut out = vec![];
    for a in AccountStore::load(&state.paths).accounts {
        let skin = match a.kind {
            auth::AccountKind::Offline => skins::default_skin(&state.paths, &a.uuid),
            auth::AccountKind::Microsoft => skins::online_skin(&state.net, &state.paths, &a.uuid, None).await.ok(),
        };
        out.push(SkinEntry { key: format!("local:{}", a.uuid), skin });
    }
    if let Some(p) = prism::detect(&settings.prism_exe) {
        for pp in p.profiles {
            let skin = if pp.uuid.len() == 32 {
                skins::online_skin(&state.net, &state.paths, &pp.uuid, pp.skin_url.as_deref()).await.ok()
            } else {
                None
            };
            out.push(SkinEntry { key: format!("prism:{}", pp.name), skin });
        }
    }
    Ok(out)
}

// ---------- skins ----------

fn prism_now(state: &AppState) -> Option<prism::PrismInfo> {
    prism::detect(&Settings::load(&state.paths).prism_exe)
}

#[tauri::command]
fn skin_library(state: State<'_, AppState>) -> Vec<skinlib::LibSkin> {
    skinlib::list(&state.paths)
}

/// Adds a skin file (the UI sends it as base64, already turned into 64×64).
#[tauri::command]
fn skin_import(state: State<'_, AppState>, name: String, png: String, variant: String) -> Res<skinlib::LibSkin> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(png.trim()).map_err(|_| "That file couldn't be read.".to_string())?;
    skinlib::add(&state.paths, &name, &bytes, &variant).map_err(err)
}

#[tauri::command]
async fn skin_from_player(state: State<'_, AppState>, player: String) -> Res<skinlib::LibSkin> {
    skinlib::add_from_player(&state.net, &state.paths, &player).await.map_err(err)
}

/// A PNG the user dropped onto the Skins window (only .png files, small enough to be a skin).
#[tauri::command]
fn read_skin_file(path: String) -> Res<String> {
    use base64::Engine;
    let p = std::path::Path::new(&path);
    if !p.extension().map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false) {
        return Err("Skins are PNG files.".into());
    }
    let meta = std::fs::metadata(p).map_err(err)?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return Err("That file is too big to be a skin.".into());
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(std::fs::read(p).map_err(err)?))
}

#[tauri::command]
fn skin_update(state: State<'_, AppState>, id: String, name: Option<String>, variant: Option<String>) -> Res<()> {
    skinlib::update(&state.paths, &id, name.as_deref(), variant.as_deref()).map_err(err)
}

#[tauri::command]
fn skin_delete(state: State<'_, AppState>, id: String) -> Res<()> {
    skinlib::remove(&state.paths, &id).map_err(err)
}

#[tauri::command]
async fn skin_account(state: State<'_, AppState>, key: String) -> Res<skinlib::AccountSkin> {
    let prism = prism_now(&state);
    skinlib::account(&state.net, &state.paths, prism.as_ref(), &key).await.map_err(err)
}

#[tauri::command]
async fn skin_apply(state: State<'_, AppState>, key: String, id: String, variant: Option<String>) -> Res<skinlib::AccountSkin> {
    let prism = prism_now(&state);
    skinlib::apply(&state.net, &state.paths, prism.as_ref(), &key, &id, variant.as_deref()).await.map_err(err)
}

#[tauri::command]
async fn skin_reset(state: State<'_, AppState>, key: String) -> Res<skinlib::AccountSkin> {
    let prism = prism_now(&state);
    skinlib::reset(&state.net, &state.paths, prism.as_ref(), &key).await.map_err(err)
}

#[tauri::command]
async fn skin_cape(state: State<'_, AppState>, key: String, cape: Option<String>) -> Res<skinlib::AccountSkin> {
    let prism = prism_now(&state);
    skinlib::set_cape(&state.net, &state.paths, prism.as_ref(), &key, cape.as_deref()).await.map_err(err)
}

#[tauri::command]
fn remove_account(state: State<'_, AppState>, uuid: String) -> Res<Vec<AccountInfo>> {
    let mut store = AccountStore::load(&state.paths);
    store.remove(&uuid);
    store.save(&state.paths).map_err(err)?;
    Ok(store.info())
}

#[derive(Serialize)]
struct LaunchInfo {
    via: String,
    account: Option<String>,
}

/// Prism starts the game itself, so Mikraze follows it by its process: "starting" while Prism
/// opens it, "in game" while it runs, then back to Play (and the crash helper looks at the session).
fn watch_prism_game(app: AppHandle, id: String, instance_dir: std::path::PathBuf, started: u64, after: AfterLaunch) {
    let st = app.state::<AppState>();
    st.running.lock().unwrap().insert(id.clone());
    let _ = app.emit("game-state", GameState { profile_id: id.clone(), running: false, exit_code: None, starting: true });
    tauri::async_runtime::spawn(async move {
        let find = |d: std::path::PathBuf| async move { tauri::async_runtime::spawn_blocking(move || prism::game_pid(&d)).await.ok().flatten() };
        // Prism may need to log in or download first: wait up to 4 minutes for the game.
        let mut pid = None;
        for _ in 0..120 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Some(p) = find(instance_dir.clone()).await {
                pid = Some(p);
                break;
            }
        }
        let st = app.state::<AppState>();
        let Some(pid) = pid else {
            st.running.lock().unwrap().remove(&id);
            let _ = app.emit("game-state", GameState { profile_id: id.clone(), running: false, exit_code: None, starting: false });
            return;
        };
        let _ = app.emit("game-state", GameState { profile_id: id.clone(), running: true, exit_code: None, starting: false });
        if after == AfterLaunch::Hide {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.minimize();
            }
        }
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            if !tauri::async_runtime::spawn_blocking(move || prism::alive(pid)).await.unwrap_or(false) {
                break;
            }
        }
        st.running.lock().unwrap().remove(&id);
        let mut crashed = None;
        {
            let _guard = st.edit_lock.lock().await;
            if let Ok(mut p) = profiles::load(&st.paths, &id) {
                crashed = crash_check(&st, &p, started, false);
                if crashed.is_none() && mikraze_core::now_secs().saturating_sub(started) >= 90 {
                    p.last_good_mods = enabled_mod_files(&st.paths, &p);
                    let _ = profiles::save(&st.paths, &p);
                }
            }
        }
        if after == AfterLaunch::Hide {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        if let Some(d) = crashed {
            let _ = app.emit("game-crashed", CrashEvent { profile_id: id.clone(), diagnosis: d });
        }
        let _ = app.emit("game-state", GameState { profile_id: id, running: false, exit_code: None, starting: false });
    });
}

fn after_launch_without_tracking(app: &AppHandle, mode: &AfterLaunch) {
    match mode {
        AfterLaunch::Close => {
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                app2.exit(0);
            });
        }
        // Prism owns the game process, so we can't see it close: minimise instead of hiding.
        AfterLaunch::Hide => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.minimize();
            }
        }
        AfterLaunch::Keep => {}
    }
}

#[tauri::command]
async fn launch_game(app: AppHandle, state: State<'_, AppState>, profile_id: String, join: Option<String>) -> Res<LaunchInfo> {
    activation::require(&state.paths).map_err(err)?;
    if state.running.lock().unwrap().contains(&profile_id) {
        return Err("This profile is already running.".into());
    }
    let settings = Settings::load(&state.paths);
    let mut profile = profiles::load(&state.paths, &profile_id).map_err(err)?;
    {
        // Keep the Mikraze HUD present and up to date (it ships inside the launcher).
        let _guard = state.edit_lock.lock().await;
        let _ = mikraze_core::hud::ensure(&state.net, &state.paths, &mut profile).await;
        // Every Fabric profile has Fabric API (unless you removed it on purpose).
        let _ = perf::ensure_fabric_api(&state.net, &state.paths, &mut profile).await;
        // Shaders added before Mikraze switched renderers by itself: fix it now.
        let mut rep = InstallReport::default();
        shader_sync(&state, &mut profile, &mut rep).await;
        if let Some(n) = rep.notes.first() {
            let _ = app.emit("mikraze://note", n.clone());
        }
    }
    // Cosmetics login for the HUD mod (capes, emotes... seen by other Mikraze players).
    mikraze_core::cosmetics::prepare(&state.paths, &state.net, &profile.id).await;
    // "Join" from Friends: quick-join their server this time only (not saved in the profile).
    let saved_join = profile.join_server.clone();
    if let Some(j) = join.as_deref().map(str::trim).filter(|j| !j.is_empty()) {
        profile.join_server = j.chars().filter(|c| !c.is_whitespace()).take(100).collect();
    }
    let mut store = AccountStore::load(&state.paths);

    // Decide how to start: our own Microsoft login, Prism, or direct/offline.
    let has_own_msa = store.active_account().map(|a| a.kind == auth::AccountKind::Microsoft).unwrap_or(false);
    let prism_info = prism::detect(&settings.prism_exe);
    let use_prism = match settings.launch_mode {
        LaunchMode::Prism => true,
        LaunchMode::Direct => false,
        LaunchMode::Auto => match settings.account_source {
            AccountSource::Prism => true,
            AccountSource::Local => false,
            AccountSource::Auto => !has_own_msa && prism_info.as_ref().map(|p| !p.accounts.is_empty()).unwrap_or(false),
        },
    };
    if use_prism {
        let info = prism_info.ok_or("Prism Launcher wasn't found. Install it from prismlauncher.org, or set its location in Settings → Online play.")?;
        if info.accounts.is_empty() {
            return Err("Log in to Prism once first: open Prism Launcher → Accounts → Add Microsoft. Then press Play again.".into());
        }
        let rep = reporter(&app, &profile_id);
        let java = launch::java_for(&state.net, &state.paths, &profile, &settings, &rep).await.map_err(err)?;
        mikraze_core::report(&rep, "Starting through Prism", 1, 1);
        let instance = prism::sync_instance(&info, &state.paths, &profile, &java, &settings).map_err(err)?;
        let account = if info.accounts.iter().any(|a| a == &settings.prism_account) {
            Some(settings.prism_account.clone())
        } else {
            info.default_account.clone().or_else(|| info.accounts.first().cloned())
        };
        prism::launch(&info, &instance, account.as_deref(), Some(&profile.join_server)).map_err(err)?;
        let started = mikraze_core::now_secs();
        let mut p = profile.clone();
        p.last_played = Some(started);
        p.join_server = saved_join.clone();
        let _ = profiles::save(&state.paths, &p);
        if settings.after_launch == AfterLaunch::Close {
            after_launch_without_tracking(&app, &settings.after_launch);
        } else {
            watch_prism_game(app.clone(), profile_id.clone(), info.instances_dir.join(&instance), started, settings.after_launch.clone());
        }
        return Ok(LaunchInfo { via: "prism".into(), account });
    }

    let mut account = store.active_account().cloned().ok_or("Add an account first (top right), or set up Prism for online play in Settings.")?;
    if let Some(fresh) = auth::ensure_fresh(&state.net, &settings.client_id, &account).await.map_err(err)? {
        store.upsert(fresh.clone());
        store.save(&state.paths).map_err(err)?;
        account = fresh;
    }

    let rep = reporter(&app, &profile_id);
    let (java, args) = launch::prepare(&state.net, &state.paths, &profile, &account, &settings, &rep)
        .await
        .map_err(err)?;

    let log_file = state.paths.game_dir(&profile_id).join("logs").join("launcher-output.log");
    let output = if settings.after_launch == AfterLaunch::Close { Output::File(log_file) } else { Output::Piped };
    let mut child = launch::spawn(&state.paths, &profile, &java, &args, output).map_err(err)?;
    let started = mikraze_core::now_secs();
    state.running.lock().unwrap().insert(profile_id.clone());
    let _ = app.emit("game-state", GameState { profile_id: profile_id.clone(), running: true, exit_code: None, starting: false });

    let launched = LaunchInfo { via: "direct".into(), account: Some(account.name.clone()) };
    match settings.after_launch {
        AfterLaunch::Close => {
            // The game keeps running on its own; quitting frees all of the launcher's memory.
            mikraze_core::playtime::start_unwatched(&state.paths, &profile_id, started);
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                app2.exit(0);
            });
            return Ok(launched);
        }
        AfterLaunch::Hide => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        AfterLaunch::Keep => {}
    }

    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
                   child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>)]
        .into_iter()
        .flatten()
    {
        let app2 = app.clone();
        let id = profile_id.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app2.emit("game-log", LogEvent { profile_id: id.clone(), line });
            }
        });
    }

    let app2 = app.clone();
    let id = profile_id.clone();
    tauri::async_runtime::spawn(async move {
        let code = child.wait().await.ok().and_then(|s| s.code());
        let mut crashed: Option<mikraze_core::crash::Diagnosis> = None;
        if let Some(st) = app2.try_state::<AppState>() {
            st.running.lock().unwrap().remove(&id);
            let _guard = st.edit_lock.lock().await;
            let played = mikraze_core::now_secs().saturating_sub(started);
            mikraze_core::playtime::add(&st.paths, &id, played);
            if let Ok(mut p) = profiles::load(&st.paths, &id) {
                let bad = code.map(|c| c != 0).unwrap_or(true);
                crashed = crash_check(&st, &p, started, bad);
                // A session that ran and closed normally: remember its mods ("what's new" next crash).
                if crashed.is_none() && !bad && played >= 60 {
                    p.last_good_mods = enabled_mod_files(&st.paths, &p);
                    let _ = profiles::save(&st.paths, &p);
                }
            }
        }
        if let Some(d) = crashed {
            let _ = app2.emit("game-crashed", CrashEvent { profile_id: id.clone(), diagnosis: d });
        }
        if let Some(w) = app2.get_webview_window("main") {
            let _ = w.show();
            let _ = w.set_focus();
        }
        let _ = app2.emit("game-state", GameState { profile_id: id, running: false, exit_code: code, starting: false });
    });
    Ok(launched)
}

// ---------------- crashes ----------------

#[derive(Clone, Serialize)]
struct CrashEvent {
    profile_id: String,
    diagnosis: mikraze_core::crash::Diagnosis,
}

fn enabled_mod_files(paths: &Paths, p: &Profile) -> Vec<String> {
    std::fs::read_dir(paths.game_dir(&p.id).join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.to_lowercase().ends_with(".jar"))
        .collect()
}

fn seen_file(paths: &Paths, id: &str) -> std::path::PathBuf {
    paths.instance(id).join("crash-seen.txt")
}

fn crash_seen(paths: &Paths, id: &str) -> u64 {
    std::fs::read_to_string(seen_file(paths, id)).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Looks for a crash of this profile since `since`; saves it and marks it seen.
fn crash_check(st: &AppState, p: &Profile, since: u64, exited_badly: bool) -> Option<mikraze_core::crash::Diagnosis> {
    let specs = st.specs.lock().unwrap().clone();
    let d = mikraze_core::crash::diagnose(&st.paths, p, since, exited_badly, specs.as_ref(), p.renderer.uses_vulkan(st.vulkan))?;
    mikraze_core::crash::save(&st.paths, &p.id, &d);
    let _ = std::fs::write(seen_file(&st.paths, &p.id), d.when.max(mikraze_core::now_secs()).to_string());
    Some(d)
}

/// Crashes Mikraze didn't see happen (games started through Prism, or with "close the launcher"):
/// checked at start and when you come back to the window.
#[tauri::command]
async fn new_crashes(state: State<'_, AppState>) -> Res<Vec<CrashEvent>> {
    let now = mikraze_core::now_secs();
    let mut out = vec![];
    for p in profiles::list(&state.paths) {
        if state.running.lock().unwrap().contains(&p.id) {
            continue;
        }
        let Some(last) = p.last_played else { continue };
        // Only the latest session, and only recent ones (no surprises about last month's crash).
        let since = last.max(crash_seen(&state.paths, &p.id) + 1).max(now.saturating_sub(2 * 86400));
        if since > now {
            continue;
        }
        if let Some(d) = crash_check(&state, &p, since, false) {
            out.push(CrashEvent { profile_id: p.id.clone(), diagnosis: d });
        }
    }
    Ok(out)
}

#[tauri::command]
fn last_crash(state: State<'_, AppState>, id: String) -> Option<mikraze_core::crash::Diagnosis> {
    mikraze_core::crash::load(&state.paths, &id)
}

/// Does one of the crash helper's buttons.
#[tauri::command]
async fn crash_fix(app: AppHandle, state: State<'_, AppState>, id: String, action: mikraze_core::crash::Action) -> Res<ProfileResult> {
    use mikraze_core::crash::Action as A;
    if state.running.lock().unwrap().contains(&id) {
        return Err("Close Minecraft first.".into());
    }
    let mut p = profiles::load(&state.paths, &id).map_err(err)?;
    let mut report = mikraze_core::modrinth::InstallReport::default();
    match action {
        A::DisableMods { files } => {
            let _guard = state.edit_lock.lock().await;
            for f in files {
                if f.contains(['/', '\\']) || f.contains("..") {
                    continue;
                }
                match mikraze_core::health::set_enabled(&state.paths, &mut p, &f, false) {
                    Ok(()) => report.installed.push(format!("Turned off {f}")),
                    Err(e) => report.skipped.push(mikraze_core::modrinth::Skipped { name: f, reason: e.to_string() }),
                }
            }
            profiles::save(&state.paths, &p).map_err(err)?;
        }
        A::SetMemory { mb } => {
            p.ram_mb = mb.clamp(1024, 32768);
            profiles::save(&state.paths, &p).map_err(err)?;
            report.installed.push(format!("Memory set to {:.1} GB", p.ram_mb as f64 / 1024.0));
        }
        A::InstallFabricApi => {
            activation::require(&state.paths).map_err(err)?;
            let _guard = state.edit_lock.lock().await;
            p.fabric_api_opt_out = false;
            match perf::ensure_fabric_api(&state.net, &state.paths, &mut p).await {
                Ok(_) => report.installed.push("Fabric API".into()),
                Err(e) => return Err(format!("Couldn't get Fabric API: {e}")),
            }
        }
        A::UseOpenGl => {
            let _guard = state.edit_lock.lock().await;
            p.renderer = Renderer::OpenGl;
            profiles::save(&state.paths, &p).map_err(err)?;
            let _ = perf::sync_renderer(&state.net, &state.paths, &mut p, false).await;
            report.installed.push("Switched to OpenGL".into());
        }
        A::ShadersOff => {
            mikraze_core::crash::shaders_off(&state.paths.game_dir(&p.id)).map_err(err)?;
            report.installed.push("Shaders turned off".into());
        }
        A::UpdateDrivers { vendor } => {
            use tauri_plugin_opener::OpenerExt;
            let url = match vendor.as_str() {
                "NVIDIA" => "https://www.nvidia.com/en-us/geforce/drivers/",
                "AMD" => "https://www.amd.com/en/support/download/drivers.html",
                "Intel" => "https://www.intel.com/content/www/us/en/support/detect.html",
                _ => "https://support.microsoft.com/en-us/windows/update-drivers-manually-in-windows-ec62f46c-ff14-c91d-eead-d7126dc1f7b6",
            };
            app.opener().open_url(url, None::<&str>).map_err(err)?;
        }
        A::OpenWorlds => {
            use tauri_plugin_opener::OpenerExt;
            app.opener().open_path(state.paths.game_dir(&p.id).join("saves").to_string_lossy(), None::<&str>).map_err(err)?;
        }
        A::OpenReport => {
            use tauri_plugin_opener::OpenerExt;
            let d = mikraze_core::crash::load(&state.paths, &id).ok_or("No crash saved for this profile.")?;
            let f = std::path::PathBuf::from(d.file.ok_or("This crash has no file (only the game log).")?);
            // Only files inside this profile.
            if !f.starts_with(state.paths.game_dir(&p.id)) {
                return Err("That file isn't in this profile.".into());
            }
            app.opener().open_path(f.to_string_lossy(), None::<&str>).map_err(err)?;
        }
        A::ModCheck => {}
    }
    Ok(ProfileResult { profile: p, report })
}

// ---------------- import ----------------

fn remember_sources(state: &AppState, found: &[Source]) {
    let mut all = state.sources.lock().unwrap();
    for s in found {
        if !all.iter().any(|x| x.id == s.id) {
            all.push(s.clone());
        }
    }
}

#[tauri::command]
async fn scan_imports(state: State<'_, AppState>) -> Res<Vec<Source>> {
    let ours = state.paths.instances();
    let found: Vec<Source> = tauri::async_runtime::spawn_blocking(importer::scan_all)
        .await
        .map_err(err)?
        .into_iter()
        .filter(|s| !s.game_dir.starts_with(&ours))
        .collect();
    remember_sources(&state, &found);
    Ok(found)
}

#[tauri::command]
async fn scan_import_folder(app: AppHandle, state: State<'_, AppState>) -> Res<Vec<Source>> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Pick a launcher or instance folder").blocking_pick_folder())
        .await
        .map_err(err)?;
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else { return Ok(vec![]) };
    let found = tauri::async_runtime::spawn_blocking(move || importer::scan_folder(&dir)).await.map_err(err)?;
    if found.is_empty() {
        return Err("No Minecraft data found in that folder. Pick the instance folder (the one with mods, saves or options.txt).".into());
    }
    remember_sources(&state, &found);
    Ok(found)
}

#[derive(Serialize)]
struct ImportResult {
    profile: Profile,
    report: ImportReport,
}

#[tauri::command]
async fn run_import(app: AppHandle, state: State<'_, AppState>, source_id: String, options: ImportOptions) -> Res<ImportResult> {
    activation::require(&state.paths).map_err(err)?;
    let source = importer::find(&state.sources.lock().unwrap(), &source_id).map_err(err)?;
    let _guard = state.edit_lock.lock().await;
    let rep = reporter(&app, &format!("import:{source_id}"));
    let use_vk = options.renderer.uses_vulkan(state.vulkan);
    let (profile, report) = importer::run(&state.net, &state.paths, &source, &options, use_vk, &rep).await.map_err(err)?;
    Ok(ImportResult { profile, report })
}

// ---------------- replays ----------------

#[tauri::command]
async fn list_replays(state: State<'_, AppState>, include_external: bool) -> Res<Vec<Replay>> {
    let paths = state.paths.clone();
    let mut external: Vec<Source> = vec![];
    if include_external {
        if state.sources.lock().unwrap().is_empty() {
            let found = tauri::async_runtime::spawn_blocking(importer::scan_all).await.map_err(err)?;
            remember_sources(&state, &found);
        }
        external = state.sources.lock().unwrap().clone();
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = vec![];
        // Prism's copy of a Mikraze profile leads to the same folder: count each file once.
        let mut seen = HashSet::new();
        for p in profiles::list(&paths) {
            for (file, kind) in replays::find_files(&paths.game_dir(&p.id)) {
                if seen.insert(std::fs::canonicalize(&file).unwrap_or(file.clone())) {
                    out.push(replays::read(&file, kind, &p.name, Some(p.id.clone())));
                }
            }
        }
        let ours = paths.instances();
        for s in external.iter().filter(|s| !s.game_dir.starts_with(&ours)) {
            for (file, kind) in replays::find_files(&s.game_dir) {
                if seen.insert(std::fs::canonicalize(&file).unwrap_or(file.clone())) {
                    out.push(replays::read(&file, kind, &format!("{} · {}", s.launcher, s.name), None));
                }
            }
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        out
    })
    .await
    .map_err(err)
}

fn replay_path(path: &str) -> Res<std::path::PathBuf> {
    let p = std::path::PathBuf::from(path);
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !(ext == "mcpr" || ext == "zip") || !p.is_file() {
        return Err("Not a replay file.".into());
    }
    Ok(p)
}

#[tauri::command]
async fn replay_thumb(state: State<'_, AppState>, path: String) -> Res<Option<String>> {
    let p = replay_path(&path)?;
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || replays::thumbnail(&paths, &p)).await.map_err(err)
}

#[derive(Serialize)]
struct ReplayLaunch {
    profile_id: String,
    profile_name: String,
    /// The Mikraze HUD can open it straight into the editor (1.21.11).
    auto_open: bool,
    installed_mod: Option<String>,
}

/// Gets a profile ready to open a replay in its editor: picks the right profile, installs
/// Flashback/ReplayMod if needed and leaves an "open this replay" note for the Mikraze HUD.
/// The frontend then presses Play on that profile.
#[tauri::command]
async fn prepare_replay(state: State<'_, AppState>, path: String) -> Res<ReplayLaunch> {
    activation::require(&state.paths).map_err(err)?;
    let file = replay_path(&path)?;
    let kind = replays::kind_of(&file).ok_or("Not a replay file.")?;
    let (slug, mod_name) = match kind {
        replays::ReplayKind::Flashback => ("flashback", "Flashback"),
        replays::ReplayKind::ReplayMod => ("replaymod", "ReplayMod"),
    };
    let info = {
        let f = file.clone();
        let k = kind.clone();
        tauri::async_runtime::spawn_blocking(move || replays::read(&f, k, "", None)).await.map_err(err)?
    };
    let all = profiles::list(&state.paths);
    // 1. The profile the replay is stored in. 2. A profile on the replay's Minecraft version,
    //    preferring one that already has the replay mod.
    let owner = all.iter().find(|p| file.starts_with(state.paths.game_dir(&p.id))).cloned();
    let picked = owner.or_else(|| {
        let same: Vec<&Profile> = all.iter().filter(|p| Some(&p.mc_version) == info.mc_version.as_ref()).collect();
        same.iter().find(|p| p.content.iter().any(|c| c.slug == slug)).or(same.first()).map(|p| (*p).clone())
    });
    let Some(picked) = picked else {
        return Err(match &info.mc_version {
            Some(v) => format!("This replay was recorded on Minecraft {v}, and you have no Mikraze profile for {v}. Create one (or import that launcher's instance) and try again."),
            None => "Couldn't tell which Minecraft version this replay is from. Import the launcher instance it came from first.".into(),
        });
    };
    let _guard = state.edit_lock.lock().await;
    let mut profile = profiles::load(&state.paths, &picked.id).map_err(err)?;
    let mut installed_mod = None;
    if !profile.content.iter().any(|c| c.slug == slug) {
        modrinth::install(&state.net, &state.paths, &mut profile, slug, ContentKind::Mod, false)
            .await
            .map_err(|e| format!("Couldn't add {mod_name} to {}: {e}", profile.name))?;
        installed_mod = Some(mod_name.to_string());
    } else if let Some(c) = profile.content.iter().find(|c| c.slug == slug && !c.enabled).map(|c| c.project_id.clone()) {
        profiles::set_enabled(&state.paths, &mut profile, &c, true).map_err(err)?;
    }
    let hud = mikraze_core::hud::ensure(&state.net, &state.paths, &mut profile).await.unwrap_or(false);
    let hud_enabled = profile.content.iter().any(|c| c.project_id == mikraze_core::hud::PROJECT_ID && c.enabled);
    let auto_open = hud && hud_enabled;
    if auto_open {
        replays::write_open_request(&state.paths.game_dir(&profile.id), &file, &kind).map_err(err)?;
    }
    Ok(ReplayLaunch { profile_id: profile.id.clone(), profile_name: profile.name.clone(), auto_open, installed_mod })
}

#[tauri::command]
fn reveal_replay(app: AppHandle, path: String) -> Res<()> {
    let p = replay_path(&path)?;
    app.opener().reveal_item_in_dir(p).map_err(err)
}

#[tauri::command]
fn delete_replay(state: State<'_, AppState>, path: String) -> Res<()> {
    let p = replay_path(&path)?;
    if !p.starts_with(state.paths.instances()) {
        return Err("Only replays in Mikraze profiles can be deleted from here.".into());
    }
    std::fs::remove_file(p).map_err(err)
}

// ---------------- replay videos ----------------

/// Exported replay videos from every profile (and other launchers, your Videos folder and folders
/// you added). Each one is allowed for the in-launcher player.
#[tauri::command]
async fn list_videos(app: AppHandle, state: State<'_, AppState>, include_external: bool) -> Res<Vec<replays::Video>> {
    let paths = state.paths.clone();
    let mut external: Vec<Source> = vec![];
    if include_external {
        if state.sources.lock().unwrap().is_empty() {
            let found = tauri::async_runtime::spawn_blocking(importer::scan_all).await.map_err(err)?;
            remember_sources(&state, &found);
        }
        external = state.sources.lock().unwrap().clone();
    }
    let extra = Settings::load(&state.paths).video_folders;
    let list = tauri::async_runtime::spawn_blocking(move || {
        let mut out: Vec<replays::Video> = vec![];
        let mut seen = HashSet::new();
        let mut add = |p: std::path::PathBuf, source: &str, id: Option<String>, out: &mut Vec<replays::Video>| {
            // Prism's copy of a Mikraze profile leads to the same folder: count each file once.
            if seen.insert(std::fs::canonicalize(&p).unwrap_or(p.clone())) {
                out.push(replays::read_video(&p, source, id));
            }
        };
        for p in profiles::list(&paths) {
            for f in replays::find_videos(&paths.game_dir(&p.id)) {
                add(f, &p.name, Some(p.id.clone()), &mut out);
            }
        }
        let ours = paths.instances();
        for s in external.iter().filter(|s| !s.game_dir.starts_with(&ours)) {
            for f in replays::find_videos(&s.game_dir) {
                add(f, &format!("{} · {}", s.launcher, s.name), None, &mut out);
            }
        }
        for d in replays::videos_folder_dirs() {
            let mut v = vec![];
            replays::videos_in(&d, 2, &mut v);
            let name = format!("Videos · {}", d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            for f in v {
                add(f, &name, None, &mut out);
            }
        }
        for d in extra {
            let d = std::path::PathBuf::from(d);
            let mut v = vec![];
            replays::videos_in(&d, 2, &mut v);
            let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            for f in v {
                add(f, &name, None, &mut out);
            }
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        out
    })
    .await
    .map_err(err)?;
    let mut list = list;
    for v in list.iter_mut() {
        v.url = state.media.url_for(std::path::Path::new(&v.path));
    }
    let _ = app;
    Ok(list)
}

fn video_path(path: &str) -> Res<std::path::PathBuf> {
    let p = std::path::PathBuf::from(path);
    if !replays::is_video(&p) || !p.is_file() {
        return Err("Not a video file.".into());
    }
    Ok(p)
}

#[tauri::command]
async fn add_video_folder(app: AppHandle, state: State<'_, AppState>) -> Res<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Folder with your replay videos").blocking_pick_folder())
        .await
        .map_err(err)?;
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let mut s = Settings::load(&state.paths);
    let d = dir.to_string_lossy().into_owned();
    if !s.video_folders.contains(&d) {
        s.video_folders.push(d.clone());
        s.save(&state.paths).map_err(err)?;
    }
    Ok(Some(d))
}

#[tauri::command]
fn reveal_video(app: AppHandle, path: String) -> Res<()> {
    app.opener().reveal_item_in_dir(video_path(&path)?).map_err(err)
}

#[tauri::command]
fn open_video_external(app: AppHandle, path: String) -> Res<()> {
    app.opener().open_path(video_path(&path)?.to_string_lossy(), None::<&str>).map_err(err)
}

#[tauri::command]
fn delete_video(state: State<'_, AppState>, path: String) -> Res<()> {
    let p = video_path(&path)?;
    if !p.starts_with(state.paths.instances()) {
        return Err("Only videos in Mikraze profiles can be deleted from here.".into());
    }
    std::fs::remove_file(p).map_err(err)
}

// ---------------- self-update ----------------

#[derive(Serialize)]
struct UpdateInfo {
    configured: bool,
    available: bool,
    current: String,
    version: Option<String>,
    notes: Option<String>,
}

fn updates_configured(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .map(|u| {
            u["pubkey"].as_str().map(|k| !k.trim().is_empty()).unwrap_or(false)
                && u["endpoints"].as_array().map(|e| !e.is_empty()).unwrap_or(false)
        })
        .unwrap_or(false)
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Res<UpdateInfo> {
    let current = app.package_info().version.to_string();
    if !updates_configured(&app) {
        return Ok(UpdateInfo { configured: false, available: false, current, version: None, notes: None });
    }
    let update = app.updater().map_err(err)?.check().await.map_err(err)?;
    Ok(match update {
        Some(u) => UpdateInfo { configured: true, available: true, current, version: Some(u.version.clone()), notes: u.body.clone() },
        None => UpdateInfo { configured: true, available: false, current, version: None, notes: None },
    })
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
    done: bool,
}

/// Downloads the new version, installs it and restarts Mikraze. Profiles and settings are untouched.
#[tauri::command]
async fn install_update(app: AppHandle) -> Res<()> {
    let update = app.updater().map_err(err)?.check().await.map_err(err)?.ok_or("You're already on the latest version.")?;
    let mut downloaded: u64 = 0;
    let a1 = app.clone();
    let a2 = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = a1.emit("update-progress", UpdateProgress { downloaded, total, done: false });
            },
            move || {
                let _ = a2.emit("update-progress", UpdateProgress { downloaded: 0, total: None, done: true });
            },
        )
        .await
        .map_err(err)?;
    app.restart();
}

// ---------------- activation ----------------

#[tauri::command]
fn activation_status(state: State<'_, AppState>) -> activation::Status {
    activation::status(&state.paths)
}

/// Every minute, asks the code server whether this PC's code is still on. A code that was turned
/// off, deleted or moved to another PC locks the launcher right away (no restart needed), and the
/// window comes back up so the tester sees it, even while it was hidden behind the game.
fn watch_activation(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let state = app.state::<AppState>();
            let before = activation::status(&state.paths);
            if !before.required || before.owner || before.code.is_none() {
                continue;
            }
            let now = activation::check(&state.paths, &state.net).await;
            if before.activated && !now.activated {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
            let _ = app.emit("activation", &now);
        }
    });
}

/// Online check: is this PC's code still on?
#[tauri::command]
async fn activation_check(state: State<'_, AppState>) -> Res<activation::Status> {
    Ok(activation::check(&state.paths, &state.net).await)
}

#[tauri::command]
async fn activate(state: State<'_, AppState>, code: String) -> Res<activation::Status> {
    activation::activate(&state.paths, &state.net, &code).await.map_err(err)
}

/// Owner only: list / create / revoke / restore / reset / delete codes on the code server.
#[tauri::command]
async fn codes_admin(state: State<'_, AppState>, action: String, body: Option<serde_json::Value>) -> Res<serde_json::Value> {
    activation::admin(&state.net, &action, body.unwrap_or_else(|| serde_json::json!({}))).await.map_err(err)
}

/// Windows: tie the window to the Start Menu shortcut (same AppUserModelID the installer gives it),
/// so the taskbar uses the shortcut's icon and pins correctly.
#[cfg(windows)]
fn set_app_user_model_id() {
    let id: Vec<u16> = "dev.mikraze.launcher\0".encode_utf16().collect();
    unsafe {
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
}

/// Windows keeps a cache of program icons. After an update replaces mikraze.exe, that cache can keep
/// a broken (blank) icon. Once per new version, ask Windows to reload icons.
#[cfg(windows)]
fn refresh_icon_cache_after_update(data_dir: &std::path::Path) {
    let marker = data_dir.join("icon-refreshed-for.txt");
    let version = env!("CARGO_PKG_VERSION");
    if std::fs::read_to_string(&marker).map(|v| v.trim() == version).unwrap_or(false) {
        return;
    }
    unsafe {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        SHChangeNotify(SHCNE_ASSOCCHANGED as _, SHCNF_IDLIST as _, std::ptr::null(), std::ptr::null());
    }
    // Same thing Windows' own tools use to rebuild the icon cache for the current user.
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("ie4uinit.exe").arg("-show").creation_flags(0x0800_0000).spawn();
    }
    let _ = std::fs::write(marker, version);
}

fn main() {
    #[cfg(windows)]
    set_app_user_model_id();
    tauri::Builder::default()
        // Must come first: a second start (e.g. double-clicking a .mkz) goes to the open window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if let Some(f) = mkz_arg(&argv) {
                let _ = app.emit("open-mkz", f);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(&root)?;
            let prev_version = previous_version(&root);
            let state = AppState {
                paths: Paths::new(root),
                net: Net::new()?,
                vulkan: vulkan::supports_vulkan_1_2(),
                edit_lock: tokio::sync::Mutex::new(()),
                running: Mutex::new(HashSet::new()),
                sources: Mutex::new(Vec::new()),
                specs: Mutex::new(None),
                media: media::Media::start()?,
                prev_version,
            };
            mikraze_core::playtime::settle_unwatched(&state.paths);
            app.manage(state);
            // Mikraze Friends: stays connected in the background as the selected account.
            app.manage(Arc::new(social::Social::default()));
            social::start(app.handle().clone(), |h: AppHandle| async move { social_login(&h).await });
            // Read this PC's hardware in the background (it differs on every PC Mikraze runs on).
            let h = app.handle().clone();
            std::thread::spawn(move || {
                let st = h.state::<AppState>();
                let _ = st.specs();
            });
            // Set the window/taskbar icon explicitly. With a frameless window Windows sometimes
            // shows a blank page in the taskbar after an in-place update otherwise.
            if let Some(w) = app.get_webview_window("main") {
                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")) {
                    let _ = w.set_icon(icon);
                }
            }
            #[cfg(windows)]
            refresh_icon_cache_after_update(&app.state::<AppState>().paths.root);
            watch_activation(app.handle().clone());
            // The HUD mod ships inside Mikraze: update it in every profile as soon as Mikraze
            // itself is updated (and tidy up old copies), whichever launcher starts the game.
            let h = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let st = h.state::<AppState>();
                let _guard = st.edit_lock.lock().await;
                let n = mikraze_core::hud::refresh_all(&st.net, &st.paths).await;
                if n > 0 {
                    let _ = h.emit("profiles-changed", n);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            social_status,
            social_send,
            social_reconnect,
            open_url,
            friend_skins,
            bootstrap,
            game_versions,
            create_profile,
            get_profile,
            update_profile,
            reapply_perf,
            delete_profile,
            search,
            install,
            set_enabled,
            remove_content,
            open_folder,
            save_settings,
            add_offline,
            login_start,
            login_finish,
            set_active_account,
            remove_account,
            select_account,
            open_prism_accounts,
            playtimes,
            pc_info,
            whats_new,
            whats_new_seen,
            tune_profiles,
            mod_health,
            fix_mods,
            new_crashes,
            last_crash,
            crash_fix,
            list_videos,
            add_video_folder,
            reveal_video,
            open_video_external,
            delete_video,
            export_profile,
            pick_mkz,
            preview_mkz,
            import_mkz,
            account_skins,
            skin_library,
            skin_import,
            skin_from_player,
            skin_update,
            read_skin_file,
            skin_delete,
            skin_account,
            skin_apply,
            skin_reset,
            skin_cape,
            launch_game,
            prism_status,
            pick_prism_exe,
            scan_imports,
            scan_import_folder,
            run_import,
            list_replays,
            replay_thumb,
            prepare_replay,
            check_update,
            activation_status,
            activate,
            activation_check,
            codes_admin,
            install_update,
            reveal_replay,
            delete_replay,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Mikraze");
}
