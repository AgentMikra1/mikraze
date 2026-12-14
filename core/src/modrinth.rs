//! Modrinth: search for mods and resource packs, and install them (with their required dependencies).

use crate::net::{DlItem, Net};
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

const API: &str = "https://api.modrinth.com/v2";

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
struct Project {
    id: String,
    slug: String,
    title: String,
    #[serde(default)]
    icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InstallReport {
    pub installed: Vec<String>,
    pub skipped: Vec<Skipped>,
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
pub async fn search(net: &Net, kind: ContentKind, query: &str, mc: &str, offset: u64) -> Result<SearchResult> {
    let mut facets = vec![
        format!("[\"project_type:{}\"]", kind.project_type()),
        format!("[\"versions:{mc}\"]"),
    ];
    if kind == ContentKind::Mod {
        facets.push("[\"categories:fabric\"]".to_string());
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
    let loaders = match kind {
        ContentKind::Mod => json_list(&["fabric"]),
        ContentKind::ResourcePack => json_list(&["minecraft"]),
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

async fn version_by_id(net: &Net, id: &str) -> Result<Version> {
    net.get_json(&format!("{API}/version/{id}")).await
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
    let mut report = InstallReport::default();
    // (project id/slug, pinned version, is dependency)
    let mut queue: VecDeque<(Option<String>, Option<String>, bool)> = VecDeque::new();
    queue.push_back((Some(project.to_string()), None, false));
    let mut seen: HashSet<String> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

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
        net.download(&DlItem { url: file.url.clone(), path: dest, sha1: Some(file.hashes.sha1.clone()), executable: false })
            .await?;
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
