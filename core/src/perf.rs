//! The performance set that every new profile gets automatically.

use crate::modrinth::{self, InstallReport};
use crate::net::Net;
use crate::paths::Paths;
use crate::profiles::{self, ContentKind, Profile};
use crate::{report, Reporter};
use anyhow::Result;

/// Proven Fabric performance mods, in install order. Each one is only added when Modrinth has a
/// build for the profile's Minecraft version and it doesn't clash with something already added.
pub const PERF_MODS: &[(&str, &str)] = &[
    ("sodium", "Rendering speed"),
    ("lithium", "Game logic, physics, mob AI"),
    ("ferrite-core", "Lower RAM use"),
    ("modernfix", "Faster startup, less RAM"),
    ("immediatelyfast", "Faster HUD, text and entity drawing"),
    ("entityculling", "Skips drawing hidden entities"),
    ("moreculling", "Skips drawing hidden block faces"),
    ("scalablelux", "Faster lighting"),
];

/// Vulkan backend (1.21.11-26.1.x) and extra optimizations on 26.2+.
pub const VULKAN_MOD: &str = "polydium";

/// Mods that are known to crash or fight with a boost mod. Checked against Modrinth slugs and
/// against the file names of imported jars (those have no Modrinth info).
const CONFLICTS: &[(&str, &[&str])] = &[
    ("sodium", &["optifine", "optifabric", "vulkanmod", "embeddium", "rubidium", "canvas-renderer"]),
    ("polydium", &["optifine", "optifabric", "vulkanmod"]),
    ("immediatelyfast", &["optifine", "optifabric"]),
    ("moreculling", &["optifine", "optifabric"]),
    ("entityculling", &["optifine", "optifabric"]),
    ("scalablelux", &["starlight", "phosphor"]),
];

/// Why a boost mod shouldn't be added to this profile, if there's a reason.
pub fn conflict(profile: &Profile, slug: &str) -> Option<String> {
    let blockers = CONFLICTS.iter().find(|(s, _)| *s == slug)?.1;
    for c in &profile.content {
        let hay = format!("{} {}", c.slug, c.file_name).to_lowercase();
        if let Some(b) = blockers.iter().find(|b| hay.contains(*b)) {
            return Some(format!("clashes with {} ({b}) already in this profile", c.title));
        }
    }
    None
}

pub async fn apply(
    net: &Net,
    paths: &Paths,
    profile: &mut Profile,
    use_vulkan: bool,
    reporter: &Reporter,
) -> Result<InstallReport> {
    let mut list: Vec<&str> = PERF_MODS.iter().map(|(s, _)| *s).collect();
    if use_vulkan {
        list.push(VULKAN_MOD);
    }
    let total = list.len() as u64;
    let mut out = InstallReport::default();
    for (i, slug) in list.iter().enumerate() {
        report(reporter, &format!("Adding performance mods ({slug})"), i as u64, total);
        if let Some(reason) = conflict(profile, slug) {
            out.skipped.push(modrinth::Skipped { name: slug.to_string(), reason });
            continue;
        }
        match modrinth::install(net, paths, profile, slug, ContentKind::Mod, true).await {
            Ok(r) => {
                out.installed.extend(r.installed);
                out.skipped.extend(r.skipped);
            }
            Err(e) => out.skipped.push(modrinth::Skipped { name: slug.to_string(), reason: e.to_string() }),
        }
    }
    if crate::hud::supports(&profile.mc_version) {
        report(reporter, "Adding the Mikraze HUD (Right Shift menu)", total, total);
        if let Ok(true) = crate::hud::ensure(net, paths, profile).await {
            out.installed.push("Mikraze HUD".into());
        }
    }
    report(reporter, "Performance mods ready", total, total);
    profiles::save(paths, profile)?;
    Ok(out)
}

/// Adds or removes the Vulkan mod after the renderer setting changes.
pub async fn sync_renderer(net: &Net, paths: &Paths, profile: &mut Profile, use_vulkan: bool) -> Result<InstallReport> {
    let installed = profile.content.iter().find(|c| c.slug == VULKAN_MOD).map(|c| c.project_id.clone());
    match (use_vulkan, installed) {
        (true, None) => modrinth::install(net, paths, profile, VULKAN_MOD, ContentKind::Mod, true).await,
        (true, Some(id)) => {
            profiles::set_enabled(paths, profile, &id, true)?;
            Ok(InstallReport::default())
        }
        (false, Some(id)) => {
            profiles::set_enabled(paths, profile, &id, false)?;
            Ok(InstallReport::default())
        }
        (false, None) => Ok(InstallReport::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{ContentEntry, ContentKind, Renderer};

    fn local(name: &str) -> ContentEntry {
        ContentEntry {
            project_id: format!("local:{name}"), slug: String::new(), title: name.into(), icon_url: None,
            version_id: String::new(), version_number: "Local file".into(), file_name: name.into(),
            kind: ContentKind::Mod, enabled: true, auto: false, dependency: false, incompatible: vec![],
        }
    }

    #[test]
    fn spots_conflicts_in_imported_profiles() {
        let mut p = Profile::new("Imported", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        assert!(conflict(&p, "sodium").is_none());
        p.content.push(local("OptiFabric-1.14.3.jar"));
        assert!(conflict(&p, "sodium").unwrap().contains("OptiFabric"));
        assert!(conflict(&p, "lithium").is_none());
        let mut v = Profile::new("VK", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        v.content.push(local("VulkanMod_1.21.11-0.6.8.jar"));
        assert!(conflict(&v, "polydium").is_some());
        assert!(conflict(&v, "sodium").is_some());
        assert!(conflict(&v, "ferrite-core").is_none());
    }
}
