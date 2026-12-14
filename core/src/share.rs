//! Share a profile as a `.mkz` file.
//!
//! A `.mkz` is a zip:
//! - `mikraze-profile.json`: name, Minecraft + Fabric version, renderer, RAM, and every mod/pack
//!   with its exact Modrinth version (so the friend gets the same versions, downloaded fresh).
//! - `files/...`: files that can't be downloaded again (mods you added yourself, mod configs,
//!   settings, server list, packs not from Modrinth, optionally worlds). Modrinth files can be
//!   bundled too, for a file that works without internet.
//! Logins, accounts, logs, screenshots and replays are never included.

use crate::modrinth::{self, InstallReport, Skipped};
use crate::net::{DlItem, Net};
use crate::paths::{ensure_parent, Paths};
use crate::profiles::{self, ContentEntry, ContentKind, Profile, Renderer};
use crate::{report, Reporter};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const EXTENSION: &str = "mkz";
const MANIFEST: &str = "mikraze-profile.json";
const FORMAT: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
pub struct ExportOptions {
    /// options.txt (video settings, keybinds) and other option files.
    pub settings: bool,
    /// servers.dat (multiplayer server list).
    pub servers: bool,
    /// config/ (mod settings).
    pub configs: bool,
    /// Resource and shader packs.
    pub packs: bool,
    /// saves/ (can be big).
    pub worlds: bool,
    /// Put Modrinth files in too, so importing works offline (bigger file).
    pub bundle_downloads: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedEntry {
    #[serde(flatten)]
    pub entry: ContentEntry,
    /// The file is inside the .mkz (otherwise it's downloaded from Modrinth by `version_id`).
    pub bundled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub made_with: String,
    pub name: String,
    pub mc_version: String,
    pub loader_version: String,
    pub renderer: Renderer,
    pub ram_mb: u32,
    #[serde(default)]
    pub join_server: String,
    pub content: Vec<SharedEntry>,
    /// What else is in `files/`, for the import preview.
    #[serde(default)]
    pub includes: Includes,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Includes {
    pub settings: bool,
    pub servers: bool,
    pub configs: bool,
    pub worlds: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportSummary {
    pub path: String,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub manifest: Manifest,
    pub bytes: u64,
    pub mods: usize,
    pub resourcepacks: usize,
    pub shaders: usize,
    pub to_download: usize,
}

const SETTINGS_FILES: &[&str] = &["options.txt", "optionsof.txt", "optionsshaders.txt"];
/// Only these may come out of a .mkz: nothing can be written outside the new profile, and no
/// launcher or Java files.
const ALLOWED_DIRS: &[&str] = &["config", "defaultconfigs", "resourcepacks", "shaderpacks", "mods", "saves", "schematics"];
const ALLOWED_FILES: &[&str] = &["options.txt", "optionsof.txt", "optionsshaders.txt", "servers.dat"];

fn is_mikraze_hud(e: &ContentEntry) -> bool {
    e.project_id == crate::hud::PROJECT_ID
}

fn from_modrinth(e: &ContentEntry) -> bool {
    !e.project_id.starts_with("local:") && !e.project_id.contains(':')
}

fn add_file<W: Write + std::io::Seek>(zip: &mut zip::ZipWriter<W>, src: &Path, name: &str) -> Result<u64> {
    let lower = name.to_lowercase();
    // Jars and zips are already compressed: storing them is much faster and barely bigger.
    let method = if lower.ends_with(".jar") || lower.ends_with(".zip") || lower.ends_with(".png") || lower.ends_with(".mca") {
        zip::CompressionMethod::Stored
    } else {
        zip::CompressionMethod::Deflated
    };
    let opts = zip::write::SimpleFileOptions::default().compression_method(method).large_file(true);
    zip.start_file(name, opts)?;
    let mut f = std::fs::File::open(src).with_context(|| format!("reading {}", src.display()))?;
    Ok(std::io::copy(&mut f, zip)?)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().map(|t| t.is_symlink()).unwrap_or(true) {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn rel_name(root: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(root).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}

/// Writes the profile to `dest` (a .mkz file).
pub fn export(paths: &Paths, profile: &Profile, opts: &ExportOptions, dest: &Path, rep: &Reporter) -> Result<ExportSummary> {
    let game = paths.game_dir(&profile.id);
    let mut files: Vec<(PathBuf, String)> = vec![]; // (on disk, name in zip under files/)
    let mut content = vec![];

    for e in &profile.content {
        if is_mikraze_hud(e) {
            continue; // every Mikraze adds its own, matching its version
        }
        if matches!(e.kind, ContentKind::ResourcePack | ContentKind::Shader) && !opts.packs {
            continue;
        }
        let disk = profile.content_path(paths, e);
        let bundle = !from_modrinth(e) || opts.bundle_downloads;
        if bundle {
            if !disk.exists() {
                continue; // file is gone: nothing to share
            }
            if let Some(n) = rel_name(&game, &disk) {
                files.push((disk.clone(), n));
            }
        }
        content.push(SharedEntry { entry: e.clone(), bundled: bundle });
    }

    // Files someone dropped into mods/ or the pack folders by hand (not in Mikraze's list):
    // bundle them too, or the friend would miss them.
    let known: std::collections::HashSet<PathBuf> = profile.content.iter().map(|e| profile.content_path(paths, e)).collect();
    let mut kinds = vec![ContentKind::Mod];
    if opts.packs {
        kinds.extend([ContentKind::ResourcePack, ContentKind::Shader]);
    }
    for kind in kinds {
        for e in std::fs::read_dir(game.join(kind.folder())).into_iter().flatten().flatten() {
            let path = e.path();
            if !path.is_file() || known.contains(&path) {
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            let lower = fname.to_lowercase();
            let ok = match kind {
                ContentKind::Mod => lower.ends_with(".jar") || lower.ends_with(".jar.disabled"),
                _ => lower.ends_with(".zip") || lower.ends_with(".zip.disabled"),
            };
            if !ok || lower.starts_with("mikraze-hud") {
                continue;
            }
            let enabled = !lower.ends_with(".disabled");
            let file_name = fname.trim_end_matches(".disabled").to_string();
            let title = file_name.trim_end_matches(".jar").trim_end_matches(".zip").to_string();
            files.push((path, format!("{}/{fname}", kind.folder())));
            content.push(SharedEntry {
                entry: ContentEntry {
                    project_id: format!("local:{}", file_name.to_lowercase()),
                    slug: title.to_lowercase(),
                    title,
                    icon_url: None,
                    version_id: String::new(),
                    version_number: String::new(),
                    file_name,
                    kind,
                    enabled,
                    auto: false,
                    dependency: false,
                    incompatible: vec![],
                },
                bundled: true,
            });
        }
    }

    let mut includes = Includes::default();
    if opts.settings {
        for f in SETTINGS_FILES {
            let p = game.join(f);
            if p.is_file() {
                files.push((p, f.to_string()));
                includes.settings = true;
            }
        }
    }
    if opts.servers && game.join("servers.dat").is_file() {
        files.push((game.join("servers.dat"), "servers.dat".into()));
        includes.servers = true;
    }
    let mut dirs = vec![];
    if opts.configs {
        dirs.extend(["config", "defaultconfigs"]);
    }
    if opts.worlds {
        dirs.push("saves");
        for e in std::fs::read_dir(game.join("saves")).into_iter().flatten().flatten() {
            if e.path().join("level.dat").exists() {
                includes.worlds.push(e.file_name().to_string_lossy().into_owned());
            }
        }
    }
    for d in dirs {
        let mut found = vec![];
        walk(&game.join(d), &mut found);
        for p in found {
            if let Some(n) = rel_name(&game, &p) {
                if d == "saves" && (n.ends_with("session.lock") || n.contains("/backups/")) {
                    continue;
                }
                files.push((p, n));
            }
        }
    }
    includes.configs = files.iter().any(|(_, n)| n.starts_with("config/") || n.starts_with("defaultconfigs/"));

    let manifest = Manifest {
        format: FORMAT,
        made_with: format!("Mikraze {}", env!("CARGO_PKG_VERSION")),
        name: profile.name.clone(),
        mc_version: profile.mc_version.clone(),
        loader_version: profile.loader_version.clone(),
        renderer: profile.renderer,
        ram_mb: profile.ram_mb,
        join_server: profile.join_server.clone(),
        content,
        includes,
    };

    ensure_parent(dest)?;
    let tmp = dest.with_extension("mkz.part");
    let result = (|| -> Result<u64> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        zip.start_file(MANIFEST, zip::write::SimpleFileOptions::default())?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        let total = files.len() as u64;
        for (i, (src, name)) in files.iter().enumerate() {
            add_file(&mut zip, src, &format!("files/{name}"))?;
            report(rep, "Packing the profile", i as u64 + 1, total);
        }
        zip.finish()?;
        Ok(total)
    })();
    let count = match result {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    std::fs::rename(&tmp, dest)?;
    Ok(ExportSummary { path: dest.to_string_lossy().into_owned(), bytes: std::fs::metadata(dest)?.len(), files: count })
}

fn open(path: &Path) -> Result<zip::ZipArchive<std::fs::File>> {
    let f = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    zip::ZipArchive::new(f).map_err(|_| anyhow!("This isn't a Mikraze profile file (.mkz)."))
}

fn read_manifest(z: &mut zip::ZipArchive<std::fs::File>) -> Result<Manifest> {
    let mut s = String::new();
    z.by_name(MANIFEST).map_err(|_| anyhow!("This isn't a Mikraze profile file (.mkz)."))?.read_to_string(&mut s)?;
    let m: Manifest = serde_json::from_str(&s).context("the profile file is damaged")?;
    if m.format > FORMAT {
        bail!("This profile was made with a newer Mikraze. Update Mikraze, then open it again.");
    }
    Ok(m)
}

/// What's in a .mkz, for the "Import shared profile" preview.
pub fn preview(path: &Path) -> Result<Preview> {
    let mut z = open(path)?;
    let manifest = read_manifest(&mut z)?;
    let count = |k: ContentKind| manifest.content.iter().filter(|c| c.entry.kind == k).count();
    Ok(Preview {
        mods: count(ContentKind::Mod),
        resourcepacks: count(ContentKind::ResourcePack),
        shaders: count(ContentKind::Shader),
        to_download: manifest.content.iter().filter(|c| !c.bundled).count(),
        bytes: std::fs::metadata(path)?.len(),
        manifest,
    })
}

/// A safe relative path inside the new profile, or None for anything that could escape it or
/// isn't game data.
fn safe_target(name: &str) -> Option<PathBuf> {
    let rel = name.strip_prefix("files/")?;
    let p = Path::new(rel);
    let mut parts = vec![];
    for c in p.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    let first = parts.first()?;
    let ok = if parts.len() == 1 { ALLOWED_FILES.contains(&first.as_str()) } else { ALLOWED_DIRS.contains(&first.as_str()) };
    if !ok || parts.iter().any(|s| s.is_empty() || s.contains(':')) {
        return None;
    }
    Some(parts.iter().collect())
}

/// Creates a new profile from a .mkz. Modrinth files that weren't bundled are downloaded
/// (exact same versions); anything that fails is listed in the report instead of stopping.
pub async fn import(net: &Net, paths: &Paths, path: &Path, name: &str, use_vulkan: bool, rep: &Reporter) -> Result<(Profile, InstallReport)> {
    let mut z = open(path)?;
    let m = read_manifest(&mut z)?;
    let name = if name.trim().is_empty() { m.name.clone() } else { name.trim().to_string() };
    let mut profile = Profile::new(&name, &m.mc_version, &m.loader_version, m.renderer, m.ram_mb.clamp(1024, 32768));
    profile.join_server = m.join_server.clone();
    profiles::save(paths, &profile)?;
    let game = paths.game_dir(&profile.id);

    let result: Result<InstallReport> = async {
        // 1. Unpack bundled files.
        let total = z.len() as u64;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            if f.is_dir() {
                continue;
            }
            let Some(rel) = safe_target(f.name()) else { continue };
            let out = game.join(rel);
            ensure_parent(&out)?;
            let mut w = std::fs::File::create(&out)?;
            std::io::copy(&mut f, &mut w)?;
            report(rep, "Unpacking", i as u64 + 1, total);
        }

        // 2. Download the rest from Modrinth, exact versions.
        let mut report_out = InstallReport::default();
        let to_get: Vec<&SharedEntry> = m.content.iter().collect();
        let n = to_get.len() as u64;
        for (i, se) in to_get.into_iter().enumerate() {
            let e = se.entry.clone();
            report(rep, &format!("Getting {}", e.title), i as u64 + 1, n);
            let dest = profile.content_path(paths, &e);
            if se.bundled {
                if dest.exists() {
                    profile.content.push(e);
                } else {
                    report_out.skipped.push(Skipped { name: e.title, reason: "missing from the file".into() });
                }
                continue;
            }
            let got: Result<()> = async {
                let v = modrinth::version_by_id(net, &e.version_id).await?;
                let file = v
                    .files
                    .iter()
                    .find(|f| f.filename == e.file_name)
                    .or_else(|| v.files.iter().find(|f| f.primary))
                    .or(v.files.first())
                    .ok_or_else(|| anyhow!("no file"))?;
                net.download(&DlItem { url: file.url.clone(), path: dest.clone(), sha1: Some(file.hashes.sha1.clone()), executable: false })
                    .await?;
                Ok(())
            }
            .await;
            match got {
                Ok(()) => {
                    report_out.installed.push(e.title.clone());
                    profile.content.push(e);
                }
                Err(err) => report_out.skipped.push(Skipped { name: e.title, reason: format!("couldn't download it ({err})") }),
            }
        }
        profiles::save(paths, &profile)?;

        // 3. Vulkan or OpenGL on this PC (adds/removes Polydium to match this GPU).
        if let Ok(r) = crate::perf::sync_renderer(net, paths, &mut profile, m.renderer.uses_vulkan(use_vulkan)).await {
            report_out.installed.extend(r.installed);
            report_out.skipped.extend(r.skipped);
        }
        profiles::save(paths, &profile)?;
        Ok(report_out)
    }
    .await;

    match result {
        Ok(r) => Ok((profile, r)),
        Err(e) => {
            // Don't leave half a profile behind.
            let _ = profiles::delete(paths, &profile.id);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn quiet() -> Reporter {
        Arc::new(|_| {})
    }

    fn entry(project_id: &str, file: &str, kind: ContentKind) -> ContentEntry {
        ContentEntry {
            project_id: project_id.into(),
            slug: file.into(),
            title: file.into(),
            icon_url: None,
            version_id: "v1".into(),
            version_number: "1.0".into(),
            file_name: file.into(),
            kind,
            enabled: true,
            auto: false,
            dependency: false,
            incompatible: vec![],
        }
    }

    #[test]
    fn exports_and_imports_a_profile() {
        let dir = std::env::temp_dir().join(format!("mkz-share-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(dir.join("data"));
        let mut p = Profile::new("PvP", "1.21.11", "0.20.1", Renderer::OpenGl, 6144);
        p.join_server = "mc.example.net".into();
        let g = paths.game_dir(&p.id);
        let w = |rel: &str, body: &str| {
            let f = g.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        };
        w("options.txt", "fov:0.9\nkey_key.sprint:key.keyboard.left.control");
        w("servers.dat", "servers");
        w("config/sodium-options.json", "{}");
        w("mods/my-own-mod.jar", "jar");
        w("mods/sodium.jar", "modrinth jar");
        w("mods/old.jar.disabled", "off");
        w("saves/World/level.dat", "lvl");
        w("logs/latest.log", "never shared");
        w("mods/dropped-in-by-hand.jar", "jar");
        p.content.push(entry("local:abc", "my-own-mod.jar", ContentKind::Mod));
        p.content.push(entry("AANobbMI", "sodium.jar", ContentKind::Mod));
        let mut off = entry("local:def", "old.jar", ContentKind::Mod);
        off.enabled = false;
        p.content.push(off);
        p.content.push(entry(crate::hud::PROJECT_ID, "mikraze-hud.jar", ContentKind::Mod));
        profiles::save(&paths, &p).unwrap();

        let opts = ExportOptions { settings: true, servers: true, configs: true, packs: true, worlds: false, bundle_downloads: false };
        let out = dir.join("PvP.mkz");
        let sum = export(&paths, &p, &opts, &out, &quiet()).unwrap();
        assert!(sum.bytes > 0);

        let pv = preview(&out).unwrap();
        assert_eq!(pv.manifest.name, "PvP");
        assert_eq!(pv.mods, 4, "HUD left out, hand-added jar included");
        assert_eq!(pv.to_download, 1, "only sodium comes from Modrinth");
        assert!(pv.manifest.includes.settings && pv.manifest.includes.servers && pv.manifest.includes.configs);
        assert!(pv.manifest.includes.worlds.is_empty());

        // Check what's inside: no logs, no world, no modrinth jar.
        let mut z = open(&out).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"files/mods/my-own-mod.jar".to_string()));
        assert!(names.contains(&"files/mods/old.jar.disabled".to_string()));
        assert!(!names.iter().any(|n| n.contains("logs") || n.contains("saves") || n.ends_with("sodium.jar")), "{names:?}");

        // Import on "another PC". The Modrinth version "v1" doesn't exist, so that download fails and is reported.
        let other = Paths::new(dir.join("friend"));
        let net = Net::new().unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (np, rep) = rt.block_on(import(&net, &other, &out, "", false, &quiet())).unwrap();
        assert_eq!(np.name, "PvP");
        assert_eq!(np.ram_mb, 6144);
        assert_eq!(np.join_server, "mc.example.net");
        assert_ne!(np.id, p.id);
        let ng = other.game_dir(&np.id);
        assert!(std::fs::read_to_string(ng.join("options.txt")).unwrap().contains("fov:0.9"));
        assert!(ng.join("config/sodium-options.json").exists());
        assert!(ng.join("mods/old.jar.disabled").exists());
        assert!(np.content.iter().any(|c| c.project_id == "local:abc"));
        assert!(ng.join("mods/dropped-in-by-hand.jar").exists());
        assert!(np.content.iter().any(|c| c.file_name == "dropped-in-by-hand.jar"));
        assert!(rep.skipped.iter().any(|s| s.name == "sodium.jar"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn refuses_paths_outside_the_profile() {
        assert!(safe_target("files/../evil.exe").is_none());
        assert!(safe_target("files/C:/Windows/x").is_none());
        assert!(safe_target("files/logs/latest.log").is_none());
        assert!(safe_target("files/launcher_accounts.json").is_none());
        assert_eq!(safe_target("files/config/a.json"), Some(PathBuf::from("config/a.json")));
        assert_eq!(safe_target("files/options.txt"), Some(PathBuf::from("options.txt")));
    }
}
