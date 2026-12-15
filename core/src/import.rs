//! Import from other launchers: finds their instances and copies settings, packs, worlds, replays
//! and mods into new Mikraze profiles.

use crate::modrinth::{self, InstallReport, Skipped};
use crate::net::Net;
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile, Renderer};
use crate::{fabric, perf, report, Reporter};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub mods: u32,
    pub resourcepacks: u32,
    pub shaderpacks: u32,
    pub worlds: u32,
    pub replays: u32,
    pub screenshots: u32,
    pub has_settings: bool,
}

/// One instance found in another launcher.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub launcher: String,
    pub name: String,
    pub game_dir: PathBuf,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub ram_mb: Option<u32>,
    pub counts: Counts,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportOptions {
    pub name: String,
    pub mc_version: String,
    pub renderer: Renderer,
    pub ram_mb: u32,
    pub settings: bool,
    pub resourcepacks: bool,
    pub shaderpacks: bool,
    pub mods: bool,
    pub worlds: bool,
    pub replays: bool,
    pub screenshots: bool,
    pub config: bool,
    pub add_boosts: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    pub copied_files: u64,
    pub mods_matched: Vec<String>,
    pub local_files: Vec<String>,
    pub skipped: Vec<Skipped>,
    pub boosts: InstallReport,
}

// ---------------- scanning ----------------

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_dir())
}

/// Where launchers keep their data, per OS.
fn launcher_roots() -> Vec<(&'static str, PathBuf, RootKind)> {
    let mut out = vec![];
    let home = env_dir("USERPROFILE").or_else(|| env_dir("HOME"));
    let appdata = env_dir("APPDATA").or_else(|| {
        home.as_ref().map(|h| if cfg!(target_os = "macos") { h.join("Library/Application Support") } else { h.join(".local/share") })
    });
    if let Some(a) = &appdata {
        out.push(("Modrinth App", a.join("ModrinthApp").join("profiles"), RootKind::Instances));
        out.push(("Modrinth App (old)", a.join("com.modrinth.theseus").join("profiles"), RootKind::Instances));
        out.push(("Prism Launcher", a.join("PrismLauncher").join("instances"), RootKind::Instances));
        out.push(("PolyMC", a.join("PolyMC").join("instances"), RootKind::Instances));
        out.push(("ATLauncher", a.join("ATLauncher").join("instances"), RootKind::Instances));
        out.push(("GDLauncher", a.join("gdlauncher_next").join("instances"), RootKind::Instances));
        out.push(("GDLauncher", a.join("gdlauncher_carbon").join("data").join("instances"), RootKind::Instances));
        let vanilla = if cfg!(target_os = "macos") { a.join("minecraft") } else { a.join(".minecraft") };
        out.push(("Minecraft Launcher / Lunar / Feather / Badlion", vanilla, RootKind::Single));
    }
    if let Some(h) = &home {
        out.push(("CurseForge", h.join("curseforge").join("minecraft").join("Instances"), RootKind::Instances));
        out.push(("Minecraft Launcher / Lunar / Feather / Badlion", h.join(".minecraft"), RootKind::Single));
    }
    out.extend(dawn_feather_roots(home.as_ref(), appdata.as_ref()));
    out
}

#[derive(Clone, Copy)]
enum RootKind {
    Single,
    Instances,
    /// Layout unknown (Dawn / Feather): search a few levels down for game folders.
    Deep,
}

/// Dawn (formerly Feather) doesn't document where it keeps profiles, so look for any folder in
/// AppData (Roaming and Local), the home folder and .minecraft whose name mentions it.
fn dawn_feather_roots(home: Option<&PathBuf>, appdata: Option<&PathBuf>) -> Vec<(&'static str, PathBuf, RootKind)> {
    let mut parents: Vec<PathBuf> = vec![];
    parents.extend(appdata.cloned());
    parents.extend(env_dir("LOCALAPPDATA"));
    parents.extend(home.cloned());
    if let Some(h) = home {
        parents.push(h.join("AppData").join("Roaming").join(".minecraft"));
    }
    if let Some(a) = appdata {
        parents.push(a.join(".minecraft"));
        parents.push(a.join("minecraft"));
    }
    let mut out = vec![];
    for parent in parents {
        let Ok(rd) = std::fs::read_dir(&parent) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !e.path().is_dir() {
                continue;
            }
            // "Dawn Launcher" is an unrelated app launcher; skip it.
            if n.contains("dawn") && !n.starts_with("dawn launcher") {
                out.push(("Dawn", e.path(), RootKind::Deep));
            } else if n.contains("feather") {
                out.push(("Feather", e.path(), RootKind::Deep));
            }
        }
    }
    out
}

/// Folders inside launcher data that never hold profiles (caches, Java, shared game files).
const SKIP_DIRS: &[&str] = &[
    "cache", "caches", "code cache", "gpucache", "dawncache", "grshadercache", "shadercache", "blob_storage", "local storage",
    "session storage", "indexeddb", "service worker", "crashpad", "logs", "log", "runtime", "runtimes", "java", "jre", "jdk",
    "assets", "libraries", "versions", "natives", "node_modules", "updates", "updater", "temp", "tmp", "webstorage", "network",
    "dictionaries", "sentry", "partitions", "shared_proto_db", "databases", "crashes", "crash-reports",
];

fn generic_name(n: &str) -> bool {
    let l = n.to_lowercase();
    ["game", "minecraft", ".minecraft", "instance", "data", "profile", "gamedir", "game-dir", "files"].contains(&l.as_str())
        || (l.len() >= 6 && l.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

/// Profiles found by the deep search often sit in folders named "game" or an id: take the name
/// (and version) from a json next to them, or from the folder around them.
fn name_from_surroundings(s: &mut Source, dir: &Path) {
    if !generic_name(&s.name) {
        return;
    }
    let mut cur = dir.parent();
    for _ in 0..2 {
        let Some(p) = cur else { break };
        let jsons: Vec<PathBuf> = std::fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.extension().map(|x| x == "json").unwrap_or(false) && std::fs::metadata(f).map(|m| m.len() < 512 * 1024).unwrap_or(false))
            .take(8)
            .collect();
        for f in jsons {
            if let Some(v) = read_json(&f) {
                if let Some(n) = find_str(&v, &["name", "displayName", "title"]).filter(|n| !n.is_empty() && !generic_name(n)) {
                    s.name = n;
                    s.mc_version = s.mc_version.take().or_else(|| find_version(&v));
                    s.loader = s.loader.take().or_else(|| find_loader(&v));
                    return;
                }
            }
        }
        let pn = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !pn.is_empty() && !generic_name(&pn) && !["profiles", "instances", "data"].contains(&pn.to_lowercase().as_str()) {
            s.name = pn;
            return;
        }
        cur = p.parent();
    }
}

/// Searches up to `depth` levels for game folders; doesn't look inside a game folder it found.
fn scan_deep(launcher: &str, root: &Path, depth: u32, out: &mut Vec<Source>) {
    if let Some(mut s) = inspect(launcher, root) {
        name_from_surroundings(&mut s, root);
        out.push(s);
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !p.is_dir() || SKIP_DIRS.contains(&n.as_str()) || e.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        scan_deep(launcher, &p, depth - 1, out);
    }
}

/// Finds every instance from every known launcher.
pub fn scan_all() -> Vec<Source> {
    let mut out: Vec<Source> = vec![];
    for (launcher, root, kind) in launcher_roots() {
        if !root.is_dir() {
            continue;
        }
        match kind {
            RootKind::Single => out.extend(inspect(launcher, &root)),
            RootKind::Instances => out.extend(scan_instances_dir(launcher, &root)),
            RootKind::Deep => {
                let mut found = vec![];
                scan_deep(launcher, &root, 4, &mut found);
                found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                out.extend(found);
            }
        }
    }
    dedupe(out)
}

/// A folder the user picked: either one game folder, or a folder full of instances.
pub fn scan_folder(dir: &Path) -> Vec<Source> {
    if let Some(s) = inspect("Folder", dir) {
        return vec![s];
    }
    let inner = scan_instances_dir("Folder", dir);
    if !inner.is_empty() {
        return inner;
    }
    // e.g. the user picked "PrismLauncher" instead of "PrismLauncher/instances"
    for sub in ["instances", "Instances", "profiles"] {
        let v = scan_instances_dir("Folder", &dir.join(sub));
        if !v.is_empty() {
            return v;
        }
    }
    // Unknown layout (e.g. Dawn's data folder): look a few levels deeper.
    let mut deep = vec![];
    scan_deep("Folder", dir, 4, &mut deep);
    deep.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dedupe(deep)
}

fn dedupe(v: Vec<Source>) -> Vec<Source> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|s| seen.insert(s.game_dir.clone())).collect()
}

fn scan_instances_dir(launcher: &str, root: &Path) -> Vec<Source> {
    let modrinth_meta = if launcher.starts_with("Modrinth") { modrinth_app_db(root) } else { HashMap::new() };
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(root) else { return out };
    for e in rd.flatten() {
        let dir = e.path();
        if !dir.is_dir() || e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Some(mut s) = inspect(launcher, &dir) {
            let key = e.file_name().to_string_lossy().to_string();
            if let Some((name, ver, loader)) = modrinth_meta.get(&key) {
                s.name = name.clone();
                s.mc_version = s.mc_version.or_else(|| Some(ver.clone()));
                s.loader = s.loader.or_else(|| Some(loader.clone()));
            }
            out.push(s);
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

const GAME_MARKERS: &[&str] = &["options.txt", "mods", "saves", "resourcepacks", "replay_recordings", "flashback"];

fn looks_like_game_dir(p: &Path) -> bool {
    p.is_dir() && GAME_MARKERS.iter().any(|m| p.join(m).exists())
}

/// Reads one instance folder (any launcher's format).
pub fn inspect(launcher: &str, dir: &Path) -> Option<Source> {
    let game_dir = [".minecraft", "minecraft", "instance", ""]
        .iter()
        .map(|s| if s.is_empty() { dir.to_path_buf() } else { dir.join(s) })
        .find(|p| looks_like_game_dir(p))?;
    let mut name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Minecraft".into());
    let mut mc = None;
    let mut loader = None;
    let mut ram = None;

    // Prism / PolyMC / MultiMC
    if let Ok(cfg) = std::fs::read_to_string(dir.join("instance.cfg")) {
        for line in cfg.lines() {
            if let Some(v) = line.strip_prefix("name=") {
                name = v.trim().to_string();
            }
            if let Some(v) = line.strip_prefix("MaxMemAlloc=") {
                ram = v.trim().parse().ok();
            }
        }
    }
    if let Some(v) = read_json(&dir.join("mmc-pack.json")) {
        for c in v["components"].as_array().into_iter().flatten() {
            match c["uid"].as_str().unwrap_or_default() {
                "net.minecraft" => mc = c["version"].as_str().map(String::from),
                "net.fabricmc.fabric-loader" => loader = Some("fabric".into()),
                "org.quiltmc.quilt-loader" => loader = Some("quilt".into()),
                "net.minecraftforge" => loader = Some("forge".into()),
                "net.neoforged" => loader = Some("neoforge".into()),
                _ => {}
            }
        }
    }
    // CurseForge
    if let Some(v) = read_json(&dir.join("minecraftinstance.json")) {
        if let Some(n) = v["name"].as_str() {
            name = n.to_string();
        }
        mc = mc.or_else(|| v["gameVersion"].as_str().map(String::from));
        if let Some(l) = v["baseModLoader"]["name"].as_str() {
            loader = Some(l.split('-').next().unwrap_or(l).to_lowercase());
        }
    }
    // Modrinth (old), ATLauncher, GDLauncher and anything else with a json next to it
    for f in ["profile.json", "instance.json", "config.json"] {
        if let Some(v) = read_json(&dir.join(f)) {
            if let Some(n) = find_str(&v, &["name"]).filter(|n| !n.is_empty()) {
                name = n;
            }
            mc = mc.or_else(|| find_version(&v));
            loader = loader.or_else(|| find_loader(&v));
        }
    }
    // Vanilla launcher: last used profile
    if let Some(v) = read_json(&game_dir.join("launcher_profiles.json")) {
        if name == ".minecraft" || name == "minecraft" {
            name = "Minecraft (.minecraft)".into();
        }
        if mc.is_none() {
            let mut best: Option<(&str, &str)> = None;
            for p in v["profiles"].as_object().into_iter().flat_map(|o| o.values()) {
                let id = p["lastVersionId"].as_str().unwrap_or_default();
                let used = p["lastUsed"].as_str().unwrap_or_default();
                if version_from_id(id).is_some() && best.map(|b| used > b.1).unwrap_or(true) {
                    best = Some((id, used));
                }
            }
            if let Some((id, _)) = best {
                mc = version_from_id(id);
                if id.contains("fabric") {
                    loader = Some("fabric".into());
                }
            }
        }
    }

    Some(Source {
        id: short_hash(&game_dir.to_string_lossy()),
        launcher: launcher.to_string(),
        name,
        counts: count(&game_dir),
        game_dir,
        mc_version: mc,
        loader,
        ram_mb: ram,
    })
}

/// Modrinth App 0.8+ keeps profile info in a SQLite database next to the profiles folder.
fn modrinth_app_db(profiles_dir: &Path) -> HashMap<String, (String, String, String)> {
    let mut out = HashMap::new();
    let Some(db) = profiles_dir.parent().map(|p| p.join("app.db")).filter(|p| p.exists()) else { return out };
    let Ok(conn) = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return out };
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(profiles)")
        .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(1))?.collect())
        .unwrap_or_default();
    let has = |c: &str| cols.iter().any(|x| x == c);
    if !(has("path") && has("name") && has("game_version")) {
        return out;
    }
    let loader_col = if has("mod_loader") { "mod_loader" } else { "''" };
    let sql = format!("SELECT path, name, game_version, {loader_col} FROM profiles");
    if let Ok(mut stmt) = conn.prepare(&sql) {
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3).unwrap_or_default()))
        });
        if let Ok(rows) = rows {
            for (path, name, ver, loader) in rows.flatten() {
                out.insert(path, (name, ver, loader.to_lowercase()));
            }
        }
    }
    out
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

fn is_mc_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    (2..=3).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        && (parts[0] == "1" || parts[0].parse::<u32>().map(|n| (24..60).contains(&n)).unwrap_or(false))
}

fn version_from_id(id: &str) -> Option<String> {
    if is_mc_version(id) {
        return Some(id.to_string());
    }
    id.rsplit('-').next().filter(|v| is_mc_version(v)).map(String::from)
}

const VERSION_KEYS: &[&str] = &["minecraftVersion", "mcVersion", "gameVersion", "game_version", "minecraft_version", "release", "id", "version"];

fn find_version(v: &Value) -> Option<String> {
    for key in VERSION_KEYS {
        if let Some(s) = find_str(v, &[key]) {
            if let Some(ver) = version_from_id(&s) {
                return Some(ver);
            }
        }
    }
    None
}

fn find_loader(v: &Value) -> Option<String> {
    let s = serde_json::to_string(v).ok()?.to_lowercase();
    ["neoforge", "fabric", "quilt", "forge"].iter().find(|l| s.contains(*l)).map(|l| l.to_string())
}

/// Depth-first search for the first string value under one of `keys`.
fn find_str(v: &Value, keys: &[&str]) -> Option<String> {
    match v {
        Value::Object(map) => {
            for k in keys {
                if let Some(Value::String(s)) = map.get(*k) {
                    return Some(s.clone());
                }
            }
            map.values().find_map(|x| find_str(x, keys))
        }
        Value::Array(a) => a.iter().find_map(|x| find_str(x, keys)),
        _ => None,
    }
}

fn short_hash(s: &str) -> String {
    hex::encode(&Sha1::digest(s.as_bytes())[..6])
}

fn count_in(dir: &Path, f: impl Fn(&std::fs::DirEntry) -> bool) -> u32 {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| f(e)).count() as u32).unwrap_or(0)
}

fn ext_is(e: &std::fs::DirEntry, exts: &[&str]) -> bool {
    let n = e.file_name().to_string_lossy().to_lowercase();
    exts.iter().any(|x| n.ends_with(x))
}

pub fn count(g: &Path) -> Counts {
    Counts {
        mods: count_in(&g.join("mods"), |e| ext_is(e, &[".jar", ".jar.disabled"])),
        resourcepacks: count_in(&g.join("resourcepacks"), |e| ext_is(e, &[".zip"]) || e.path().is_dir()),
        shaderpacks: count_in(&g.join("shaderpacks"), |e| ext_is(e, &[".zip"]) || e.path().is_dir()),
        worlds: count_in(&g.join("saves"), |e| e.path().join("level.dat").exists()),
        replays: crate::replays::find_files(g).len() as u32,
        screenshots: count_in(&g.join("screenshots"), |e| ext_is(e, &[".png", ".jpg"])),
        has_settings: g.join("options.txt").exists(),
    }
}

// ---------------- importing ----------------

const SETTINGS_FILES: &[&str] = &[
    "options.txt",
    "optionsof.txt",
    "optionsshaders.txt",
    "servers.dat",
    "servers.dat_old",
    "hotbar.nbt",
];

fn list_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            list_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Copies whole folders/files from the source game dir into the profile, with progress.
fn copy_tree(src_root: &Path, dst_root: &Path, rels: &[&str], reporter: &Reporter) -> Result<u64> {
    let mut files = vec![];
    for rel in rels {
        let p = src_root.join(rel);
        if p.is_dir() {
            list_files(&p, &mut files);
        } else if p.is_file() {
            files.push(p);
        }
    }
    let total = files.len() as u64;
    for (i, f) in files.iter().enumerate() {
        let rel = f.strip_prefix(src_root)?;
        let dst = dst_root.join(rel);
        crate::paths::ensure_parent(&dst)?;
        std::fs::copy(f, &dst)?;
        if i % 25 == 0 || i as u64 + 1 == total {
            report(reporter, "Copying your files", i as u64 + 1, total);
        }
    }
    Ok(total)
}

fn sha1_file(p: &Path) -> Option<String> {
    Some(hex::encode(Sha1::digest(std::fs::read(p).ok()?)))
}

fn local_entry(file_name: &str, kind: ContentKind, enabled: bool) -> ContentEntry {
    ContentEntry {
        project_id: format!("local:{file_name}"),
        slug: String::new(),
        title: file_name.trim_end_matches(".disabled").trim_end_matches(".jar").trim_end_matches(".zip").to_string(),
        icon_url: None,
        version_id: String::new(),
        version_number: "Local file".into(),
        file_name: file_name.trim_end_matches(".disabled").to_string(),
        kind,
        enabled,
        auto: false,
        dependency: false,
        incompatible: vec![],
    }
}

pub async fn run(
    net: &Net,
    paths: &Paths,
    source: &Source,
    opts: &ImportOptions,
    use_vulkan: bool,
    reporter: &Reporter,
) -> Result<(Profile, ImportReport)> {
    let mut rep = ImportReport::default();
    report(reporter, "Setting up profile", 0, 1);
    let loader = fabric::latest_loader(net, &opts.mc_version).await?;
    let name = if opts.name.trim().is_empty() { source.name.clone() } else { opts.name.clone() };
    let mut profile = Profile::new(&name, &opts.mc_version, &loader, opts.renderer, opts.ram_mb.clamp(1024, 32768));
    profiles::save(paths, &profile)?;
    let src = source.game_dir.clone();
    let dst = paths.game_dir(&profile.id);

    // 1. Plain folders and files.
    let mut rels: Vec<&str> = vec![];
    if opts.settings {
        rels.extend(SETTINGS_FILES);
    }
    if opts.shaderpacks {
        rels.push("shaderpacks");
    }
    if opts.worlds {
        rels.push("saves");
    }
    if opts.replays {
        rels.extend(["replay_recordings", "flashback"]);
    }
    if opts.screenshots {
        rels.push("screenshots");
    }
    if opts.config {
        rels.push("config");
    }
    {
        let (src, dst, r) = (src.clone(), dst.clone(), reporter.clone());
        let rels: Vec<String> = rels.iter().map(|s| s.to_string()).collect();
        rep.copied_files += tokio::task::spawn_blocking(move || {
            let rels: Vec<&str> = rels.iter().map(|s| s.as_str()).collect();
            copy_tree(&src, &dst, &rels, &r)
        })
        .await??;
    }

    // 2. Resource packs: copy them all, and recognise the ones that are on Modrinth.
    if opts.resourcepacks {
        let packs: Vec<PathBuf> = std::fs::read_dir(src.join("resourcepacks"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        let zips: Vec<PathBuf> = packs.iter().filter(|p| p.is_file()).cloned().collect();
        let known = identify(net, &zips).await;
        let total = packs.len() as u64;
        for (i, p) in packs.iter().enumerate() {
            report(reporter, "Copying resource packs", i as u64, total);
            let fname = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            let to = dst.join("resourcepacks").join(&fname);
            if p.is_dir() {
                let parent = p.parent().unwrap_or(p).to_path_buf();
                let (n, d, r) = (fname.clone(), dst.join("resourcepacks"), reporter.clone());
                rep.copied_files += tokio::task::spawn_blocking(move || copy_tree(&parent, &d, &[n.as_str()], &r)).await??;
                continue; // folder packs aren't tracked as content entries
            }
            std::fs::copy(p, &to)?;
            rep.copied_files += 1;
            let entry = match known.get(p) {
                Some(k) if !profile.has_project(&k.project_id) => k.to_entry(&fname, ContentKind::ResourcePack),
                _ => local_entry(&fname, ContentKind::ResourcePack, true),
            };
            if !profile.content.iter().any(|c| c.file_name == entry.file_name) {
                profile.content.push(entry);
            }
        }
        profiles::save(paths, &profile)?;
    }

    // 3. Mods: re-download the right Fabric build of every mod Modrinth recognises.
    //    Unknown jars are copied only when the version and loader match, since they'd crash otherwise.
    if opts.mods {
        let jars: Vec<PathBuf> = std::fs::read_dir(src.join("mods"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.to_string_lossy().to_lowercase();
                p.is_file() && (n.ends_with(".jar") || n.ends_with(".jar.disabled"))
            })
            .collect();
        let known = identify(net, &jars).await;
        let same_setup = source.mc_version.as_deref() == Some(opts.mc_version.as_str())
            && matches!(source.loader.as_deref(), Some("fabric") | Some("quilt") | None);
        let total = jars.len() as u64;
        for (i, jar) in jars.iter().enumerate() {
            let fname = jar.file_name().unwrap_or_default().to_string_lossy().to_string();
            report(reporter, "Matching your mods", i as u64, total);
            let enabled = !fname.ends_with(".disabled");
            // Dawn's/Lunar's own client mod: it only runs inside that launcher and crashes here.
            if let Some(l) = crate::compat::read_jar(jar).and_then(|m| m.launcher_only) {
                rep.skipped.push(Skipped { name: fname, reason: format!("{l}'s own client mod: it only works inside {l}") });
                continue;
            }
            match known.get(jar) {
                Some(k) => {
                    if profile.has_project(&k.project_id) {
                        continue;
                    }
                    match modrinth::install(net, paths, &mut profile, &k.project_id, ContentKind::Mod, false).await {
                        Ok(r) => {
                            rep.mods_matched.extend(r.installed);
                            rep.skipped.extend(r.skipped);
                            if !enabled {
                                let _ = profiles::set_enabled(paths, &mut profile, &k.project_id, false);
                            }
                        }
                        Err(e) => rep.skipped.push(Skipped { name: k.title.clone(), reason: e.to_string() }),
                    }
                }
                None if same_setup => {
                    let entry = local_entry(&fname, ContentKind::Mod, enabled);
                    let to = profile.content_path(paths, &entry);
                    crate::paths::ensure_parent(&to)?;
                    std::fs::copy(jar, &to)?;
                    rep.copied_files += 1;
                    rep.local_files.push(entry.title.clone());
                    profile.content.push(entry);
                }
                None => rep.skipped.push(Skipped {
                    name: fname,
                    reason: "not on Modrinth and made for a different version/loader".into(),
                }),
            }
        }
        profiles::save(paths, &profile)?;
    }

    // 4. Performance boosts on top.
    if opts.add_boosts {
        rep.boosts = perf::apply(net, paths, &mut profile, use_vulkan, reporter).await?;
    }
    profiles::save(paths, &profile)?;
    report(reporter, "Import done", 1, 1);
    Ok((profile, rep))
}

/// A file Modrinth recognised by its hash.
struct Known {
    project_id: String,
    version_id: String,
    version_number: String,
    title: String,
    slug: String,
    icon_url: Option<String>,
}

impl Known {
    fn to_entry(&self, file_name: &str, kind: ContentKind) -> ContentEntry {
        ContentEntry {
            project_id: self.project_id.clone(),
            slug: self.slug.clone(),
            title: self.title.clone(),
            icon_url: self.icon_url.clone(),
            version_id: self.version_id.clone(),
            version_number: self.version_number.clone(),
            file_name: file_name.to_string(),
            kind,
            enabled: true,
            auto: false,
            dependency: false,
            incompatible: vec![],
        }
    }
}

#[derive(Deserialize)]
struct ProjectLite {
    id: String,
    slug: String,
    title: String,
    icon_url: Option<String>,
}

/// Looks files up on Modrinth by SHA-1. Network problems just mean "not recognised".
async fn identify(net: &Net, files: &[PathBuf]) -> HashMap<PathBuf, Known> {
    let mut out = HashMap::new();
    if files.is_empty() {
        return out;
    }
    let hashes: Vec<(PathBuf, String)> = files.iter().filter_map(|f| sha1_file(f).map(|h| (f.clone(), h))).collect();
    let body = serde_json::json!({ "hashes": hashes.iter().map(|(_, h)| h).collect::<Vec<_>>(), "algorithm": "sha1" });
    let Ok(resp) = net.client.post("https://api.modrinth.com/v2/version_files").json(&body).send().await else { return out };
    let Ok(map) = resp.json::<HashMap<String, Value>>().await else { return out };

    let ids: Vec<String> = map.values().filter_map(|v| v["project_id"].as_str().map(String::from)).collect();
    let mut projects: HashMap<String, ProjectLite> = HashMap::new();
    for chunk in ids.chunks(100) {
        let list = serde_json::to_string(chunk).unwrap_or_default();
        let url = format!("https://api.modrinth.com/v2/projects?ids={}", urlencoding::encode(&list));
        if let Ok(ps) = net.get_json::<Vec<ProjectLite>>(&url).await {
            for p in ps {
                projects.insert(p.id.clone(), p);
            }
        }
    }
    for (path, hash) in hashes {
        let Some(v) = map.get(&hash) else { continue };
        let Some(pid) = v["project_id"].as_str() else { continue };
        let p = projects.get(pid);
        out.insert(
            path,
            Known {
                project_id: pid.to_string(),
                version_id: v["id"].as_str().unwrap_or_default().to_string(),
                version_number: v["version_number"].as_str().unwrap_or_default().to_string(),
                title: p.map(|p| p.title.clone()).unwrap_or_else(|| pid.to_string()),
                slug: p.map(|p| p.slug.clone()).unwrap_or_default(),
                icon_url: p.and_then(|p| p.icon_url.clone()),
            },
        );
    }
    out
}

pub fn find(sources: &[Source], id: &str) -> Result<Source> {
    sources.iter().find(|s| s.id == id).cloned().ok_or_else(|| anyhow!("source not found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(version_from_id("fabric-loader-0.16.9-1.21.11").as_deref(), Some("1.21.11"));
        assert_eq!(version_from_id("1.20.1").as_deref(), Some("1.20.1"));
        assert_eq!(version_from_id("26.1.2").as_deref(), Some("26.1.2"));
        assert_eq!(version_from_id("latest-release"), None);
        assert_eq!(version_from_id("0.16.9"), None);
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn reads_prism_and_curseforge() {
        let tmp = std::env::temp_dir().join(format!("mikraze-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        // Prism
        let prism = tmp.join("prism/instances/PvP");
        std::fs::create_dir_all(&prism).unwrap();
        std::fs::write(prism.join("instance.cfg"), "[General]\nname=PvP Pack\nMaxMemAlloc=6144\n").unwrap();
        std::fs::write(prism.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.11"},{"uid":"net.fabricmc.fabric-loader","version":"0.17.3"}]}"#).unwrap();
        touch(&prism.join(".minecraft/options.txt"));
        touch(&prism.join(".minecraft/mods/sodium.jar"));
        touch(&prism.join(".minecraft/saves/World1/level.dat"));
        touch(&prism.join(".minecraft/flashback/replays/Clip.zip"));
        touch(&prism.join(".minecraft/replay_recordings/2026-12-01.mcpr"));
        // CurseForge
        let cf = tmp.join("cf/Instances/Survival");
        touch(&cf.join("resourcepacks/Faithful.zip"));
        std::fs::write(cf.join("minecraftinstance.json"), r#"{"name":"Survival+","gameVersion":"1.20.1","baseModLoader":{"name":"forge-47.2.0"}}"#).unwrap();

        let p = scan_folder(&tmp.join("prism"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "PvP Pack");
        assert_eq!(p[0].mc_version.as_deref(), Some("1.21.11"));
        assert_eq!(p[0].loader.as_deref(), Some("fabric"));
        assert_eq!(p[0].ram_mb, Some(6144));
        assert_eq!(p[0].counts.mods, 1);
        assert_eq!(p[0].counts.worlds, 1);
        assert_eq!(p[0].counts.replays, 2);
        assert!(p[0].counts.has_settings);

        let c = scan_folder(&tmp.join("cf/Instances"));
        assert_eq!(c[0].name, "Survival+");
        assert_eq!(c[0].mc_version.as_deref(), Some("1.20.1"));
        assert_eq!(c[0].loader.as_deref(), Some("forge"));
        assert_eq!(c[0].counts.resourcepacks, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn finds_dawn_profiles_deep_inside_its_data_folder() {
        let tmp = std::env::temp_dir().join(format!("mkz-dawn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join(".dawn");
        touch(&root.join("Cache/Cache_Data/options.txt")); // a cache folder is never a profile
        touch(&root.join("data/profiles/3f2a9c/game/mods/sodium.jar"));
        touch(&root.join("data/profiles/3f2a9c/game/options.txt"));
        touch(&root.join("data/profiles/77b1/game/saves/World/level.dat"));
        std::fs::write(root.join("data/profiles/3f2a9c/profile.json"), r#"{"name":"PvP 1.21","gameVersion":"1.21.11","loader":"fabric"}"#).unwrap();
        std::fs::create_dir_all(root.join("data/profiles/Survival/game/mods")).unwrap();
        let mut found = vec![];
        scan_deep("Dawn", &root, 4, &mut found);
        assert_eq!(found.len(), 3, "{found:?}");
        let mut names: Vec<_> = found.iter().map(|s| s.name.clone()).collect();
        names.sort();
        assert!(names.contains(&"PvP 1.21".to_string()) && names.contains(&"Survival".to_string()), "{names:?}");
        assert_eq!(found.iter().find(|s| s.name == "PvP 1.21").unwrap().mc_version.as_deref(), Some("1.21.11"));
        assert!(found.iter().all(|s| s.launcher == "Dawn" && s.game_dir.ends_with("game")));
        assert_eq!(found.iter().map(|s| s.counts.mods).sum::<u32>(), 1);
        // Browsing to the data folder by hand finds the same profiles.
        assert_eq!(scan_folder(&root).len(), 3);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_modrinth_app_database() {
        let tmp = std::env::temp_dir().join(format!("mikraze-mr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        touch(&tmp.join("ModrinthApp/profiles/pvp_1/options.txt"));
        let conn = rusqlite::Connection::open(tmp.join("ModrinthApp/app.db")).unwrap();
        conn.execute_batch("CREATE TABLE profiles (path TEXT, name TEXT, icon_path TEXT, game_version TEXT, mod_loader TEXT);
            INSERT INTO profiles VALUES ('pvp_1','PvP Practice',NULL,'1.21.11','fabric');").unwrap();
        drop(conn);
        let v = scan_instances_dir("Modrinth App", &tmp.join("ModrinthApp/profiles"));
        assert_eq!(v[0].name, "PvP Practice");
        assert_eq!(v[0].mc_version.as_deref(), Some("1.21.11"));
        assert_eq!(v[0].loader.as_deref(), Some("fabric"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn copies_selected_folders() {
        let tmp = std::env::temp_dir().join(format!("mikraze-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        touch(&tmp.join("src/options.txt"));
        touch(&tmp.join("src/saves/W/level.dat"));
        touch(&tmp.join("src/saves/W/region/r.0.0.mca"));
        touch(&tmp.join("src/logs/latest.log"));
        let r: Reporter = std::sync::Arc::new(|_| {});
        let n = copy_tree(&tmp.join("src"), &tmp.join("dst"), &["options.txt", "saves", "missing"], &r).unwrap();
        assert_eq!(n, 3);
        assert!(tmp.join("dst/saves/W/region/r.0.0.mca").exists());
        assert!(!tmp.join("dst/logs").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
