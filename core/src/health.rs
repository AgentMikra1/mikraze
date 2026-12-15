//! Mod check: finds what will crash or break a profile, and fixes it.
//!
//! Everything is read from the jars themselves (fabric.mod.json), so it works for imported
//! profiles full of plain jars too:
//! - mods made for another Minecraft version
//! - missing dependencies (or ones that are turned off, or too old)
//! - two copies of the same mod
//! - mods that crash together ("breaks") or may cause problems ("conflicts")
//! - a Fabric loader that's too old for a mod
//! Online, Modrinth says which mods have newer versions for this Minecraft version; that's also
//! how wrong-version mods get fixed.

use crate::compat::{self, compare_versions, matches, ModMeta};
use crate::modrinth::{self, Skipped, Version};
use crate::net::{DlItem, Net};
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile};
use anyhow::{anyhow, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The game won't start or will crash.
    Error,
    /// Might cause problems.
    Warning,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Fix {
    /// Replace the jar with the newest version for this Minecraft version (from Modrinth).
    Update { file: String },
    Disable { file: String },
    Enable { file: String },
    /// Get a missing mod from Modrinth.
    Install { mod_id: String },
    /// Use a newer Fabric loader.
    Loader,
    /// Set the profile's memory (to fit this PC).
    Memory { mb: u32 },
    /// Nothing automatic (e.g. a dependency that isn't on Modrinth).
    Manual,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub id: String,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub fix: Fix,
    pub fix_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub file: String,
    pub name: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    pub updates: Vec<Update>,
    pub mods: usize,
    /// Modrinth was asked (updates and fixes for wrong-version mods are known).
    pub online: bool,
    pub online_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct FixReport {
    pub done: Vec<String>,
    pub failed: Vec<Skipped>,
}

/// Provided by Minecraft/Fabric itself, never a separate mod.
const BUILTIN: &[&str] = &["minecraft", "java", "fabricloader", "fabric-loader", "mixinextras"];

struct Jar {
    file: String,
    path: PathBuf,
    meta: ModMeta,
    enabled: bool,
}

fn base_name(file: &str) -> &str {
    file.strip_suffix(".disabled").unwrap_or(file)
}

fn jars(paths: &Paths, profile: &Profile) -> Vec<Jar> {
    let dir = paths.game_dir(&profile.id).join(ContentKind::Mod.folder());
    let mut out = vec![];
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        let l = file.to_lowercase();
        let enabled = l.ends_with(".jar");
        if !enabled && !l.ends_with(".jar.disabled") {
            continue;
        }
        if let Some(meta) = compat::read_jar(&e.path()) {
            out.push(Jar { file, path: e.path(), meta, enabled });
        }
    }
    out.sort_by(|a, b| a.file.to_lowercase().cmp(&b.file.to_lowercase()));
    out
}

fn ids(m: &ModMeta) -> impl Iterator<Item = (&str, &str)> {
    std::iter::once((m.id.as_str(), m.version.as_str()))
        .chain(m.provides.iter().map(move |p| (p.as_str(), m.version.as_str())))
        .chain(m.bundled.iter().map(|(i, v)| (i.as_str(), v.as_str())))
}

fn pretty_req(reqs: &[String]) -> String {
    let r = reqs.join(" or ");
    if r == "*" { "any version".into() } else { r }
}

/// Checks the profile from the jars alone (instant, no internet).
pub fn analyze(paths: &Paths, profile: &Profile) -> Report {
    let all = jars(paths, profile);
    let on: Vec<&Jar> = all.iter().filter(|j| j.enabled).collect();
    let mut issues: Vec<Issue> = vec![];
    let mut push = |i: Issue| {
        if !issues.iter().any(|x| x.id == i.id) {
            issues.push(i);
        }
    };

    // Who provides each id (top-level jars only, for "too old" fixes), and everything provided.
    let mut provided: HashMap<&str, Vec<(&str, &Jar)>> = HashMap::new();
    for j in &on {
        for (id, ver) in ids(&j.meta) {
            provided.entry(id).or_default().push((ver, j));
        }
    }

    // 1. Duplicates: Fabric refuses to start with two copies of a mod.
    let mut by_id: HashMap<&str, Vec<&Jar>> = HashMap::new();
    for j in &on {
        by_id.entry(j.meta.id.as_str()).or_default().push(j);
    }
    for (id, mut list) in by_id {
        if list.len() < 2 || BUILTIN.contains(&id) {
            continue;
        }
        list.sort_by(|a, b| compare_versions(&b.meta.version, &a.meta.version));
        let keep = list[0];
        for old in &list[1..] {
            push(Issue {
                id: format!("dup:{}", old.file),
                severity: Severity::Error,
                title: format!("{} is in here twice", keep.meta.name),
                detail: format!("{} ({}) and {} ({}). Minecraft won't start with both.", keep.file, keep.meta.version, old.file, old.meta.version),
                fix: Fix::Disable { file: old.file.clone() },
                fix_label: format!("Keep {}, turn off the other", keep.meta.version),
            });
        }
    }

    for j in &on {
        let m = &j.meta;
        // 1b. A launcher's own client mod (e.g. Dawn's, copied over in an import).
        if let Some(l) = m.launcher_only {
            push(Issue {
                id: format!("launcher:{}", j.file),
                severity: Severity::Error,
                title: format!("{} only works inside {l}", m.name),
                detail: format!("It's {l}'s own client mod (Mikraze has its own: the Right Shift menu). Outside {l} it crashes the game on startup."),
                fix: Fix::Disable { file: j.file.clone() },
                fix_label: format!("Turn off {}", m.name),
            });
            continue; // its dependencies are {l}'s own libraries
        }
        // 2. Made for another Minecraft version.
        if let Some((_, reqs)) = m.depends.iter().find(|(id, _)| id == "minecraft") {
            if !matches(&profile.mc_version, reqs) {
                push(Issue {
                    id: format!("mc:{}", j.file),
                    severity: Severity::Error,
                    title: format!("{} is made for Minecraft {}", m.name, pretty_req(reqs)),
                    detail: format!("This profile is {}. Version {} of the mod won't load.", profile.mc_version, m.version),
                    fix: Fix::Update { file: j.file.clone() },
                    fix_label: format!("Get the {} version", profile.mc_version),
                });
            }
        }
        // 3. Fabric loader too old.
        if let Some((_, reqs)) = m.depends.iter().find(|(id, _)| id == "fabricloader" || id == "fabric-loader") {
            if !matches(&profile.loader_version, reqs) {
                push(Issue {
                    id: "loader".into(),
                    severity: Severity::Error,
                    title: format!("{} needs a newer Fabric loader", m.name),
                    detail: format!("It wants Fabric {}; this profile has {}.", pretty_req(reqs), profile.loader_version),
                    fix: Fix::Loader,
                    fix_label: "Update Fabric loader".into(),
                });
            }
        }
        // 4. Dependencies.
        for (dep, reqs) in &m.depends {
            if BUILTIN.contains(&dep.as_str()) {
                continue;
            }
            match provided.get(dep.as_str()) {
                None => {
                    let off = all.iter().find(|o| !o.enabled && ids(&o.meta).any(|(i, _)| i == dep));
                    let (fix, label, detail) = match off {
                        Some(o) => (Fix::Enable { file: o.file.clone() }, format!("Turn on {}", o.meta.name), format!("{} is in the profile but turned off.", o.meta.name)),
                        None => (Fix::Install { mod_id: dep.clone() }, format!("Install {dep}"), "Without it the game won't start.".to_string()),
                    };
                    push(Issue { id: format!("dep:{}:{dep}", j.file), severity: Severity::Error, title: format!("{} needs {dep}", m.name), detail, fix, fix_label: label });
                }
                Some(list) => {
                    if !list.iter().any(|(v, _)| matches(v, reqs)) {
                        // Only top-level jars can be updated on their own.
                        if let Some((v, pj)) = list.iter().find(|(_, pj)| ids(&pj.meta).take(1 + pj.meta.provides.len()).any(|(i, _)| i == dep)) {
                            push(Issue {
                                id: format!("old:{}:{dep}", j.file),
                                severity: Severity::Error,
                                title: format!("{} needs a different {}", m.name, pj.meta.name),
                                detail: format!("It wants {dep} {}; this profile has {v}.", pretty_req(reqs)),
                                fix: Fix::Update { file: pj.file.clone() },
                                fix_label: format!("Update {}", pj.meta.name),
                            });
                        }
                    }
                }
            }
        }
    }

    // 5. Mods that crash together / may cause problems.
    let auto_files: HashSet<String> = profile.content.iter().filter(|c| c.auto).map(|c| c.file_name.clone()).collect();
    for a in &on {
        for b in &on {
            if std::ptr::eq(*a, *b) {
                continue;
            }
            for (list, sev) in [(&a.meta.breaks, Severity::Error), (&a.meta.conflicts, Severity::Warning)] {
                let hit = list.iter().find(|(id, reqs)| ids(&b.meta).take(1 + b.meta.provides.len()).any(|(i, _)| i == id) && matches(&b.meta.version, reqs));
                let Some((_, reqs)) = hit else { continue };
                // Turn off the one Mikraze added automatically if there is one, else the one named.
                let off = if auto_files.contains(base_name(&a.file)) && !auto_files.contains(base_name(&b.file)) { a } else { b };
                let mut pair = [a.file.as_str(), b.file.as_str()];
                pair.sort();
                let limited = reqs.iter().any(|r| r != "*");
                push(Issue {
                    id: format!("clash:{}:{}", pair[0], pair[1]),
                    severity: sev,
                    title: if sev == Severity::Error {
                        format!("{} crashes with {}", a.meta.name, b.meta.name)
                    } else {
                        format!("{} may cause problems with {}", a.meta.name, b.meta.name)
                    },
                    detail: if limited {
                        format!("{} doesn't work with {} {} ({} here). A newer {} may fix it.", a.meta.name, b.meta.name, pretty_req(reqs), b.meta.version, b.meta.name)
                    } else {
                        format!("{} says it doesn't work together with {}.", a.meta.name, b.meta.name)
                    },
                    fix: if limited { Fix::Update { file: b.file.clone() } } else { Fix::Disable { file: off.file.clone() } },
                    fix_label: if limited { format!("Update {}", b.meta.name) } else { format!("Turn off {}", off.meta.name) },
                });
            }
        }
    }

    issues.sort_by_key(|i| (i.severity != Severity::Error, i.title.clone()));
    Report { issues, updates: vec![], mods: on.len(), online: false, online_error: None }
}

/// Memory that doesn't suit this PC: more than it can spare, or too little for the mods.
pub fn memory_issue(profile: &Profile, specs: &crate::pcinfo::Specs, mods: usize) -> Option<Issue> {
    let max = crate::pcinfo::max_ram_mb(specs.ram_mb);
    let want = crate::pcinfo::ram_for(specs, mods);
    let gb = |mb: u32| { let g = mb as f64 / 1024.0; if g.fract() == 0.0 { format!("{g:.0} GB") } else { format!("{g:.1} GB") } };
    let total = gb(specs.ram_mb as u32);
    if profile.ram_mb > max {
        Some(Issue {
            id: "memory".into(),
            severity: Severity::Warning,
            title: format!("{} of memory is too much for this PC", gb(profile.ram_mb)),
            detail: format!("This PC has {total}. Giving Minecraft more than {} makes Windows slow down and the game stutter.", gb(max)),
            fix: Fix::Memory { mb: want },
            fix_label: format!("Set to {}", gb(want)),
        })
    } else if (profile.ram_mb as f64) < want as f64 * 0.75 {
        Some(Issue {
            id: "memory".into(),
            severity: Severity::Warning,
            title: format!("{} of memory is low for {mods} mods", gb(profile.ram_mb)),
            detail: format!("The game may freeze or crash when it runs out. {} suits this profile on this PC ({total}).", gb(want)),
            fix: Fix::Memory { mb: want },
            fix_label: format!("Set to {}", gb(want)),
        })
    } else {
        None
    }
}

fn sha1_of(p: &Path) -> Option<String> {
    use sha1::{Digest, Sha1};
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha1::new();
    std::io::copy(&mut f, &mut h).ok()?;
    Some(hex::encode(h.finalize()))
}

fn primary(v: &Version) -> Option<&modrinth::VersionFile> {
    v.files.iter().find(|f| f.primary).or(v.files.first())
}

/// Asks Modrinth for the newest version of every jar for this Minecraft version (one request).
async fn latest_versions(net: &Net, profile: &Profile, jars: &[Jar]) -> Result<HashMap<String, Version>> {
    let hashed: Vec<(String, String)> = jars.iter().filter_map(|j| sha1_of(&j.path).map(|h| (j.file.clone(), h))).collect();
    if hashed.is_empty() {
        return Ok(HashMap::new());
    }
    let body = serde_json::json!({
        "hashes": hashed.iter().map(|(_, h)| h).collect::<Vec<_>>(),
        "algorithm": "sha1",
        "loaders": ["fabric"],
        "game_versions": [profile.mc_version],
    });
    let resp = net.client.post(format!("{}/version_files/update", modrinth::api())).json(&body).send().await?.error_for_status()?;
    let map: HashMap<String, Version> = resp.json().await?;
    let mut out = HashMap::new();
    for (file, hash) in hashed {
        if let Some(v) = map.get(&hash) {
            // Same file = already the newest.
            if primary(v).map(|f| f.hashes.sha1 != hash).unwrap_or(false) {
                out.insert(file, v.clone());
            }
        }
    }
    Ok(out)
}

/// The full check: jars plus Modrinth (updates, and whether wrong-version mods can be fixed).
pub async fn check(net: &Net, paths: &Paths, profile: &Profile) -> Report {
    let mut r = analyze(paths, profile);
    let all = jars(paths, profile);
    match latest_versions(net, profile, &all).await {
        Ok(newer) => {
            r.online = true;
            for i in r.issues.iter_mut() {
                if let Fix::Update { file } = &i.fix {
                    if !newer.contains_key(file) {
                        // No build for this Minecraft version: the only fix is turning it off.
                        let name = all.iter().find(|j| &j.file == file).map(|j| j.meta.name.clone()).unwrap_or(file.clone());
                        i.detail.push_str(&format!(" There's no {} version of {name} on Modrinth yet.", profile.mc_version));
                        i.fix = Fix::Disable { file: file.clone() };
                        i.fix_label = format!("Turn off {name}");
                    }
                }
            }
            for i in r.issues.iter_mut() {
                if let Fix::Install { mod_id } = &i.fix {
                    if let Ok(None) = find_project(net, mod_id, &profile.mc_version).await {
                        i.detail = format!("{mod_id} isn't on Modrinth for {}. Download it from the mod's own page.", profile.mc_version);
                        i.fix = Fix::Manual;
                        i.fix_label = "Find it manually".into();
                    }
                }
            }
            let fixing: HashSet<String> = r.issues.iter().filter_map(|i| if let Fix::Update { file } = &i.fix { Some(file.clone()) } else { None }).collect();
            for j in all.iter().filter(|j| j.enabled) {
                if let Some(v) = newer.get(&j.file) {
                    if !fixing.contains(&j.file) {
                        r.updates.push(Update { file: j.file.clone(), name: j.meta.name.clone(), from: j.meta.version.clone(), to: v.version_number.clone() });
                    }
                }
            }
        }
        Err(_) => r.online_error = Some("Couldn't reach Modrinth, so updates aren't checked and missing mods can't be downloaded right now.".into()),
    }
    r
}

/// A Modrinth project for a Fabric mod id (ids are usually the slug, sometimes with _ for -).
/// Err = Modrinth couldn't be reached; Ok(None) = it's not there.
async fn find_project(net: &Net, mod_id: &str, mc: &str) -> Result<Option<String>> {
    let mut tries = vec![mod_id.to_string()];
    if mod_id.contains('_') {
        tries.push(mod_id.replace('_', "-"));
    }
    for t in tries {
        if modrinth::compatible_version(net, &t, ContentKind::Mod, mc).await?.is_some() {
            return Ok(Some(t));
        }
    }
    Ok(None)
}

const OFFLINE: &str = "couldn't reach Modrinth (offline?)";

fn entry_for<'a>(profile: &'a mut Profile, file: &str) -> Option<&'a mut ContentEntry> {
    let base = base_name(file);
    profile.content.iter_mut().find(|c| c.kind == ContentKind::Mod && c.file_name == base)
}

pub fn set_enabled(paths: &Paths, profile: &mut Profile, file: &str, on: bool) -> Result<()> {
    let dir = paths.game_dir(&profile.id).join(ContentKind::Mod.folder());
    let base = base_name(file).to_string();
    let (from, to) = if on { (format!("{base}.disabled"), base.clone()) } else { (base.clone(), format!("{base}.disabled")) };
    if dir.join(&from).exists() {
        std::fs::rename(dir.join(&from), dir.join(&to))?;
    } else if !dir.join(&to).exists() {
        return Err(anyhow!("{base} isn't in the mods folder any more"));
    }
    if let Some(e) = entry_for(profile, &base) {
        e.enabled = on;
    }
    // The Mikraze HUD remembers when you remove it on purpose.
    // (Only when no other copy of it is still on: turning off an old duplicate isn't removing it.)
    if base.starts_with("mikraze-hud") && !on
        && !profile.content.iter().any(|c| c.project_id == crate::hud::PROJECT_ID && c.enabled)
    {
        profile.hud_opt_out = true;
    }
    Ok(())
}

/// Swaps a jar for a newer one, keeping it on/off as it was.
async fn replace(net: &Net, paths: &Paths, profile: &mut Profile, file: &str, v: &Version) -> Result<String> {
    let f = primary(v).ok_or_else(|| anyhow!("no file"))?;
    let dir = paths.game_dir(&profile.id).join(ContentKind::Mod.folder());
    let enabled = !file.ends_with(".disabled");
    let incoming = paths.root.join("cache").join("incoming").join(&f.filename);
    net.download(&DlItem { url: f.url.clone(), path: incoming.clone(), sha1: Some(f.hashes.sha1.clone()), executable: false }).await?;
    let target = dir.join(if enabled { f.filename.clone() } else { format!("{}.disabled", f.filename) });
    let old = dir.join(file);
    if old != target {
        let _ = std::fs::remove_file(&old);
    }
    std::fs::rename(&incoming, &target).or_else(|_| std::fs::copy(&incoming, &target).map(|_| ()))?;
    let _ = std::fs::remove_file(&incoming);

    let info = modrinth::project_info(net, &v.project_id).await.ok();
    let base = base_name(file).to_string();
    match entry_for(profile, &base) {
        Some(e) => {
            e.project_id = v.project_id.clone();
            e.version_id = v.id.clone();
            e.version_number = v.version_number.clone();
            e.file_name = f.filename.clone();
            if let Some(p) = &info {
                e.slug = p.slug.clone();
                e.title = p.title.clone();
                e.icon_url = p.icon_url.clone();
            }
        }
        None => profile.content.push(ContentEntry {
            project_id: v.project_id.clone(),
            slug: info.as_ref().map(|p| p.slug.clone()).unwrap_or_default(),
            title: info.as_ref().map(|p| p.title.clone()).unwrap_or(f.filename.clone()),
            icon_url: info.as_ref().and_then(|p| p.icon_url.clone()),
            version_id: v.id.clone(),
            version_number: v.version_number.clone(),
            file_name: f.filename.clone(),
            kind: ContentKind::Mod,
            enabled,
            auto: false,
            dependency: false,
            incompatible: vec![],
        }),
    }
    Ok(format!("{} → {}", info.map(|p| p.title).unwrap_or(f.filename.clone()), v.version_number))
}

/// Applies fixes. `issue_ids`: None = every issue with an automatic fix (and whatever those fixes
/// reveal), Some(list) = only those. `update_files`: jars to update (from `Report::updates`).
/// Saves the profile.
pub async fn fix(net: &Net, paths: &Paths, profile: &mut Profile, issue_ids: Option<&[String]>, update_files: &[String]) -> FixReport {
    let mut out = FixReport::default();
    if issue_ids.map(|l| l.is_empty()).unwrap_or(false) && update_files.is_empty() {
        return out;
    }
    // Two rounds: an update can bring a new dependency, a fix can reveal the next problem.
    for round in 0..2 {
        let report = check(net, paths, profile).await;
        let all = jars(paths, profile);
        let (newer, online) = match latest_versions(net, profile, &all).await {
            Ok(n) => (n, true),
            Err(_) => (HashMap::new(), false),
        };
        let done_before = out.done.len();
        let wanted: Vec<Issue> = report
            .issues
            .into_iter()
            .filter(|i| i.fix != Fix::Manual)
            .filter(|i| issue_ids.map(|l| l.contains(&i.id)).unwrap_or(true))
            .collect();
        if round == 1 && issue_ids.is_some() {
            break; // only the picked ones
        }
        let mut done_files: HashSet<String> = HashSet::new();
        let mut loader_done = false;
        for i in &wanted {
            let r: Result<String> = async {
                match &i.fix {
                    Fix::Update { file } => {
                        if !done_files.insert(file.clone()) {
                            return Ok(String::new());
                        }
                        let v = newer.get(file).ok_or_else(|| if online { anyhow!("no {} version on Modrinth", profile.mc_version) } else { anyhow!(OFFLINE) })?;
                        replace(net, paths, profile, file, v).await
                    }
                    Fix::Disable { file } => {
                        if !done_files.insert(file.clone()) {
                            return Ok(String::new());
                        }
                        set_enabled(paths, profile, file, false)?;
                        Ok(format!("Turned off {}", base_name(file)))
                    }
                    Fix::Enable { file } => {
                        set_enabled(paths, profile, file, true)?;
                        Ok(format!("Turned on {}", base_name(file)))
                    }
                    Fix::Install { mod_id } => {
                        let slug = find_project(net, mod_id, &profile.mc_version)
                            .await
                            .map_err(|_| anyhow!(OFFLINE))?
                            .ok_or_else(|| anyhow!("not on Modrinth"))?;
                        if profile.has_project(&slug) {
                            return Ok(String::new());
                        }
                        let rep = modrinth::install(net, paths, profile, &slug, ContentKind::Mod, false).await?;
                        Ok(format!("Installed {}", rep.installed.join(", ")))
                    }
                    Fix::Loader => {
                        if loader_done {
                            return Ok(String::new());
                        }
                        loader_done = true;
                        let l = crate::fabric::latest_loader(net, &profile.mc_version).await?;
                        profile.loader_version = l.clone();
                        Ok(format!("Fabric loader → {l}"))
                    }
                    Fix::Memory { .. } | Fix::Manual => Ok(String::new()),
                }
            }
            .await;
            match r {
                Ok(s) if !s.is_empty() => out.done.push(s),
                Ok(_) => {}
                Err(e) => {
                    if !out.failed.iter().any(|f| f.name == i.title) {
                        out.failed.push(Skipped { name: i.title.clone(), reason: e.to_string() });
                    }
                }
            }
            let _ = profiles::save(paths, profile);
        }
        if round == 0 {
            for file in update_files {
                if let Some(v) = newer.get(file) {
                    match replace(net, paths, profile, file, v).await {
                        Ok(s) => out.done.push(s),
                        Err(e) => out.failed.push(Skipped { name: file.clone(), reason: if online { e.to_string() } else { OFFLINE.into() } }),
                    }
                    let _ = profiles::save(paths, profile);
                }
            }
        }
        // Another round only helps if this one changed something.
        if wanted.is_empty() || out.done.len() == done_before {
            break;
        }
    }
    let _ = profiles::save(paths, profile);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Renderer;
    use std::io::Write;

    fn jar(dir: &Path, file: &str, json: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join(file)).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(json.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    fn jar_with_nested(dir: &Path, file: &str, json: &str, inner_path: &str, inner_json: &str) {
        let mut inner = std::io::Cursor::new(vec![]);
        {
            let mut z = zip::ZipWriter::new(&mut inner);
            z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(inner_json.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        std::fs::create_dir_all(dir).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join(file)).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(json.as_bytes()).unwrap();
        z.start_file(inner_path, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&inner.into_inner()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn finds_every_kind_of_problem() {
        let dir = std::env::temp_dir().join(format!("mkz-health-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        let p = Profile::new("T", "1.21.11", "0.16.0", Renderer::Auto, 4096);
        profiles::save(&paths, &p).unwrap();
        let mods = paths.game_dir(&p.id).join("mods");
        // Fabric API, with a module bundled inside (other mods depend on the module id).
        jar_with_nested(&mods, "fabric-api.jar", r#"{"id":"fabric-api","version":"0.141.7","jars":[{"file":"META-INF/jars/base.jar"}]}"#,
            "META-INF/jars/base.jar", r#"{"id":"fabric-api-base","version":"1.0.4"}"#);
        // Fine: needs fabric-api-base (bundled) and 1.21.11.
        jar(&mods, "ok.jar", r#"{"id":"okmod","version":"1","depends":{"fabric-api-base":"*","minecraft":"~1.21.11","fabricloader":">=0.15"}}"#);
        // Wrong Minecraft version.
        jar(&mods, "old.jar", r#"{"id":"oldmod","name":"Old Mod","version":"2","depends":{"minecraft":"1.20.1"}}"#);
        // Needs a missing mod, and one that's turned off.
        jar(&mods, "needs.jar", r#"{"id":"needs","name":"Needy","version":"1","depends":{"cloth-config":"*","owo":">=0.12"}}"#);
        jar(&mods, "owo.jar.disabled", r#"{"id":"owo","name":"oωo","version":"0.12.5"}"#);
        // Two copies.
        jar(&mods, "sodium-0.8.10.jar", r#"{"id":"sodium","name":"Sodium","version":"0.8.10"}"#);
        jar(&mods, "sodium-0.8.12.jar", r#"{"id":"sodium","name":"Sodium","version":"0.8.12","breaks":{"optifabric":"*"}}"#);
        // Crashes with sodium.
        jar(&mods, "optifabric.jar", r#"{"id":"optifabric","name":"OptiFabric","version":"1.14"}"#);
        // Dawn's own client mod, copied over from a Dawn profile.
        jar(&mods, "dawn-fabric.jar", r#"{"id":"dawn","name":"Dawn","version":"2.0","depends":{"dawn-libs":"*"},"entrypoints":{"preLaunch":["net.digitalingot.feather.external.VulkanModMacGuard"]}}"#);
        // Needs a newer loader.
        jar(&mods, "new.jar", r#"{"id":"newmod","name":"New","version":"1","depends":{"fabricloader":">=0.17"}}"#);

        let r = analyze(&paths, &p);
        let find = |prefix: &str| r.issues.iter().find(|i| i.id.starts_with(prefix)).unwrap_or_else(|| panic!("{prefix}: {:#?}", r.issues));
        assert_eq!(find("mc:old.jar").fix, Fix::Update { file: "old.jar".into() });
        assert_eq!(find("dep:needs.jar:cloth-config").fix, Fix::Install { mod_id: "cloth-config".into() });
        assert_eq!(find("dep:needs.jar:owo").fix, Fix::Enable { file: "owo.jar.disabled".into() });
        assert_eq!(find("dup:").fix, Fix::Disable { file: "sodium-0.8.10.jar".into() }, "keeps the newest");
        assert!(find("clash:").title.contains("crashes with OptiFabric"));
        assert_eq!(find("clash:").fix, Fix::Disable { file: "optifabric.jar".into() });
        assert_eq!(find("loader").fix, Fix::Loader);
        assert_eq!(find("launcher:dawn-fabric.jar").fix, Fix::Disable { file: "dawn-fabric.jar".into() });
        assert!(!r.issues.iter().any(|i| i.id.starts_with("dep:dawn-fabric.jar")), "Dawn's own libraries aren't reported as missing mods");
        assert!(!r.issues.iter().any(|i| i.id.contains("ok.jar")), "bundled module counts as installed: {:#?}", r.issues);
        assert!(r.issues.iter().all(|i| i.severity == Severity::Error));

        // Offline fixes work without Modrinth.
        let mut p2 = p.clone();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let net = Net::new().unwrap();
        let ids: Vec<String> = r.issues.iter().filter(|i| matches!(i.fix, Fix::Disable { .. } | Fix::Enable { .. })).map(|i| i.id.clone()).collect();
        let fr = rt.block_on(fix(&net, &paths, &mut p2, Some(&ids), &[]));
        assert!(fr.done.iter().any(|d| d.contains("Turned on owo.jar")), "{fr:?}");
        assert!(mods.join("sodium-0.8.10.jar.disabled").exists() && mods.join("optifabric.jar.disabled").exists());
        let after = analyze(&paths, &p2);
        assert!(!after.issues.iter().any(|i| i.id.starts_with("dup:") || i.id.starts_with("clash:") || i.id == "dep:needs.jar:owo"), "{:#?}", after.issues);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Updates and fixes through a fake Modrinth (runs only when MIKRAZE_TEST_MODRINTH is set;
    /// the fake server reads which jar hash gets which update from MIKRAZE_TEST_HASHES).
    #[test]
    fn fixes_and_updates_through_modrinth() {
        if std::env::var("MIKRAZE_TEST_MODRINTH").is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("mkz-health2-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        let mut p = Profile::new("T", "1.21.11", "0.17.0", Renderer::Auto, 4096);
        profiles::save(&paths, &p).unwrap();
        let mods = paths.game_dir(&p.id).join("mods");
        jar(&mods, "old.jar", r#"{"id":"oldmod","name":"Old Mod","version":"2","depends":{"minecraft":"1.20.1"}}"#);
        jar(&mods, "gone.jar", r#"{"id":"gonemod","name":"Gone","version":"1","depends":{"minecraft":"1.20.1"}}"#);
        jar(&mods, "needs.jar", r#"{"id":"needs","name":"Needy","version":"1","depends":{"cloth-config":"*","nowhere":"*"}}"#);
        jar(&mods, "sodium.jar", r#"{"id":"sodium","name":"Sodium","version":"0.8.12"}"#);
        let h = |f: &str| sha1_of(&mods.join(f)).unwrap();
        std::fs::write(std::env::var("MIKRAZE_TEST_HASHES").unwrap(), serde_json::json!({ h("old.jar"): "OLD3", h("sodium.jar"): "SOD13" }).to_string()).unwrap();
        let net = Net::new().unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

        let r = rt.block_on(check(&net, &paths, &p));
        assert!(r.online, "{:?}", r.online_error);
        let get = |id: &str| r.issues.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id}: {:#?}", r.issues)).clone();
        assert_eq!(get("mc:old.jar").fix, Fix::Update { file: "old.jar".into() });
        assert_eq!(get("mc:gone.jar").fix, Fix::Disable { file: "gone.jar".into() }, "no build for 1.21.11");
        assert_eq!(get("dep:needs.jar:cloth-config").fix, Fix::Install { mod_id: "cloth-config".into() });
        assert_eq!(get("dep:needs.jar:nowhere").fix, Fix::Manual);
        assert_eq!(r.updates.len(), 1);
        assert_eq!((r.updates[0].file.as_str(), r.updates[0].to.as_str()), ("sodium.jar", "0.8.13"));

        let fr = rt.block_on(fix(&net, &paths, &mut p, None, &["sodium.jar".to_string()]));
        assert!(fr.failed.is_empty(), "{fr:?}");
        assert!(mods.join("oldmod-1.21.11.jar").exists() && !mods.join("old.jar").exists());
        assert!(mods.join("gone.jar.disabled").exists());
        assert!(mods.join("cloth-config-21.jar").exists());
        assert!(mods.join("sodium-0.8.13.jar").exists() && !mods.join("sodium.jar").exists());
        let e = p.content.iter().find(|c| c.file_name == "oldmod-1.21.11.jar").expect("entry for the update");
        assert_eq!((e.title.as_str(), e.version_number.as_str()), ("Old Mod", "3"));
        let after = analyze(&paths, &p);
        assert_eq!(after.issues.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["dep:needs.jar:nowhere"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
