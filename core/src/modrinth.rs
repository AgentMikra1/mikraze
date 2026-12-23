//! Modrinth: search for mods and resource packs, and install them (with their required dependencies).

use crate::compat;
use crate::net::{DlItem, Net};
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

const MODRINTH: &str = "https://api.modrinth.com/v2";

/// Tests can point this at a fake Modrinth.
pub(crate) fn api() -> String {
    #[cfg(test)]
    if let Ok(v) = std::env::var("MIKRAZE_TEST_MODRINTH") {
        return v;
    }
    MODRINTH.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub total_hits: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    #[serde(default)]
    pub version_type: String,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hashes {
    pub sha1: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

pub async fn project_info(net: &Net, id: &str) -> Result<Project> {
    net.get_json(&format!("{}/project/{}", api(), urlencoding::encode(id))).await
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InstallReport {
    pub installed: Vec<String>,
    pub skipped: Vec<Skipped>,
    /// Things worth telling you (like "switched to OpenGL").
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

fn json_list(items: &[&str]) -> String {
    let inner: Vec<String> = items.iter().map(|s| format!("\"{s}\"")).collect();
    urlencoding::encode(&format!("[{}]", inner.join(","))).into_owned()
}

/// Searches Modrinth for things that work with this profile's Minecraft version.
/// `category` narrows mods down to one Modrinth category (e.g. "optimization" for the Performance tab).
pub async fn search(net: &Net, kind: ContentKind, query: &str, mc: &str, offset: u64, category: Option<&str>) -> Result<SearchResult> {
    #[allow(non_snake_case)]
    let API = api();
    let mut facets = vec![
        format!("[\"project_type:{}\"]", kind.project_type()),
        format!("[\"versions:{mc}\"]"),
    ];
    if kind == ContentKind::Mod {
        facets.push("[\"categories:fabric\"]".to_string());
    }
    if kind == ContentKind::Shader {
        facets.push("[\"categories:iris\",\"categories:optifine\"]".to_string());
    }
    if kind == ContentKind::Mod {
        if let Some(c) = category.filter(|c| c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')) {
            facets.push(format!("[\"categories:{c}\"]"));
        }
    }
    let facets = urlencoding::encode(&format!("[{}]", facets.join(","))).into_owned();
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!(
        "{API}/search?query={}&facets={facets}&index={index}&limit=20&offset={offset}",
        urlencoding::encode(query.trim())
    );
    net.get_json(&url).await
}

/// Newest version of a project for this Minecraft version (releases preferred over betas).
pub async fn compatible_version(net: &Net, project: &str, kind: ContentKind, mc: &str) -> Result<Option<Version>> {
    #[allow(non_snake_case)]
    let API = api();
    let loaders = match kind {
        ContentKind::Mod => json_list(&["fabric"]),
        ContentKind::ResourcePack => json_list(&["minecraft"]),
        // Iris loads both Iris and OptiFine-format packs.
        ContentKind::Shader => json_list(&["iris", "optifine"]),
    };
    let url = format!(
        "{API}/project/{}/version?game_versions={}&loaders={loaders}",
        urlencoding::encode(project),
        json_list(&[mc])
    );
    let versions: Vec<Version> = match net.get_json(&url).await {
        Ok(v) => v,
        Err(e) if e.to_string().contains("404") => return Ok(None),
        Err(e) => return Err(e),
    };
    let release = versions.iter().find(|v| v.version_type == "release").cloned();
    Ok(release.or_else(|| versions.into_iter().next()))
}

pub async fn version_by_id(net: &Net, id: &str) -> Result<Version> {
    #[allow(non_snake_case)]
    let API = api();
    net.get_json(&format!("{API}/version/{id}")).await
}

/// Shader packs need the Iris mod. Adds it (with Sodium, which it needs) unless the profile
/// already has Iris, as a Modrinth mod or as any jar that says it is Iris.
pub async fn ensure_iris(net: &Net, paths: &Paths, profile: &mut Profile) -> InstallReport {
    let has = profile.content.iter().any(|c| c.slug == "iris")
        || compat::scan(paths, profile).iter().any(|m| m.meta.id == "iris" || m.meta.provides.iter().any(|p| p == "iris"));
    if has {
        return InstallReport::default();
    }
    match install(net, paths, profile, "iris", ContentKind::Mod, false).await {
        Ok(r) => r,
        Err(e) => InstallReport {
            installed: vec![],
            skipped: vec![Skipped { name: "Iris (needed for shaders)".into(), reason: e.to_string() }],
            notes: vec![],
        },
    }
}

/// Imported mods only carry what the import could identify. Fills in what Modrinth says each
/// of them can't run next to, so new installs can be checked against it.
async fn fill_incompatible(net: &Net, profile: &mut Profile) {
    #[allow(non_snake_case)]
    let API = api();
    let want: Vec<String> = profile
        .content
        .iter()
        .filter(|c| c.kind == ContentKind::Mod && !c.version_id.is_empty() && !c.project_id.starts_with("local:") && c.incompatible.is_empty())
        .map(|c| c.version_id.clone())
        .collect();
    for chunk in want.chunks(80) {
        let ids: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let Ok(versions) = net.get_json::<Vec<Version>>(&format!("{API}/versions?ids={}", json_list(&ids))).await else { return };
        for v in versions {
            let inc: Vec<String> = v
                .dependencies
                .iter()
                .filter(|d| d.dependency_type == "incompatible")
                .filter_map(|d| d.project_id.clone())
                .collect();
            if let Some(c) = profile.content.iter_mut().find(|c| c.version_id == v.id) {
                c.incompatible = inc;
            }
        }
    }
}

fn move_file(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    crate::paths::ensure_parent(to)?;
    if std::fs::rename(from, to).is_err() {
        std::fs::copy(from, to)?;
        let _ = std::fs::remove_file(from);
    }
    Ok(())
}

/// Installs a project into a profile, plus everything it requires.
/// Skips (with a reason) anything that has no build for this version or clashes with an installed mod.
pub async fn install(
    net: &Net,
    paths: &Paths,
    profile: &mut Profile,
    project: &str,
    kind: ContentKind,
    auto: bool,
) -> Result<InstallReport> {
    #[allow(non_snake_case)]
    let API = api();
    let mut report = InstallReport::default();
    // (project id/slug, pinned version, is dependency)
    let mut queue: VecDeque<(Option<String>, Option<String>, bool)> = VecDeque::new();
    queue.push_back((Some(project.to_string()), None, false));
    let mut seen: HashSet<String> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    // What's really in the mods folder, read from the jars themselves.
    let mut on_disk = if kind == ContentKind::Mod {
        fill_incompatible(net, profile).await;
        compat::scan(paths, profile)
    } else {
        vec![]
    };

    while let Some((proj, pinned, is_dep)) = queue.pop_front() {
        if let Some(p) = &proj {
            if !seen.insert(p.clone()) || profile.content.iter().any(|c| &c.project_id == p || &c.slug == p) {
                continue;
            }
        }
        let version = match (&pinned, &proj) {
            (Some(vid), _) => Some(version_by_id(net, vid).await?),
            (None, Some(p)) => compatible_version(net, p, kind, &profile.mc_version).await?,
            (None, None) => None,
        };
        let Some(version) = version else {
            let name = proj.clone().unwrap_or_default();
            if is_dep {
                report.skipped.push(Skipped { name, reason: format!("required by another mod but has no {} build", profile.mc_version) });
                continue;
            }
            if auto {
                report.skipped.push(Skipped { name, reason: format!("no build for {} yet", profile.mc_version) });
                return Ok(report);
            }
            return Err(anyhow!("No version for Minecraft {} yet", profile.mc_version));
        };
        if profile.has_project(&version.project_id) || !seen_ids.insert(version.project_id.clone()) {
            continue;
        }

        let info: Project = net.get_json(&format!("{API}/project/{}", version.project_id)).await?;

        // Compatibility both ways: does the new file reject something installed, or the reverse?
        let incompatible: Vec<String> = version
            .dependencies
            .iter()
            .filter(|d| d.dependency_type == "incompatible")
            .filter_map(|d| d.project_id.clone())
            .collect();
        let clash = profile
            .content
            .iter()
            .find(|c| incompatible.contains(&c.project_id) || c.incompatible.contains(&info.id));
        if let Some(c) = clash {
            let reason = format!("doesn't work together with {}", c.title);
            if auto || is_dep {
                report.skipped.push(Skipped { name: info.title, reason });
                continue;
            }
            return Err(anyhow!("{} {reason}", info.title));
        }

        let file = version
            .files
            .iter()
            .find(|f| f.primary)
            .or(version.files.first())
            .ok_or_else(|| anyhow!("{} has no downloadable file", info.title))?;
        let entry = ContentEntry {
            project_id: info.id.clone(),
            slug: info.slug.clone(),
            title: info.title.clone(),
            icon_url: info.icon_url.clone(),
            version_id: version.id.clone(),
            version_number: version.version_number.clone(),
            file_name: file.filename.clone(),
            kind,
            enabled: true,
            auto,
            dependency: is_dep,
            incompatible,
        };
        let dest = profile.content_path(paths, &entry);
        // Download next to the profile first, check it, then move it in. An imported jar that
        // happens to have the same file name is never touched.
        let incoming = paths.root.join("cache").join("incoming").join(&file.filename);
        net.download(&DlItem { url: file.url.clone(), path: incoming.clone(), sha1: Some(file.hashes.sha1.clone()), executable: false })
            .await?;
        if kind == ContentKind::Mod {
            if let Some(meta) = compat::read_jar(&incoming) {
                match compat::check(&meta, &on_disk) {
                    // A dependency that's already there (as any file) is fine: nothing to do.
                    Some(compat::Problem::Duplicate(_)) if is_dep => {
                        let _ = std::fs::remove_file(&incoming);
                        continue;
                    }
                    // Fabric only warns about soft conflicts; manual installs and dependencies go ahead.
                    Some(compat::Problem::Conflicts(_)) if !auto => {}
                    Some(problem) => {
                        let _ = std::fs::remove_file(&incoming);
                        let reason = problem.reason();
                        if auto || is_dep {
                            report.skipped.push(Skipped { name: info.title, reason });
                            continue;
                        }
                        return Err(anyhow!("{} {reason}", info.title));
                    }
                    None => {}
                }
                on_disk.push(compat::Installed { file: file.filename.clone(), meta });
            }
        }
        if dest.exists() {
            let _ = std::fs::remove_file(&incoming);
            if auto || is_dep {
                report.skipped.push(Skipped { name: info.title, reason: format!("a file named {} is already there", file.filename) });
                continue;
            }
            return Err(anyhow!("A file named {} is already in this profile", file.filename));
        }
        move_file(&incoming, &dest)?;
        profile.content.push(entry);
        report.installed.push(info.title);

        for dep in version.dependencies.iter().filter(|d| d.dependency_type == "required") {
            queue.push_back((dep.project_id.clone(), dep.version_id.clone(), true));
        }
    }
    profiles::save(paths, profile)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodes_lists() {
        assert_eq!(json_list(&["fabric"]), "%5B%22fabric%22%5D");
    }
}
