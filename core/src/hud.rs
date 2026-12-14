//! The Mikraze HUD mod (Right Shift menu). The jar is built into the launcher and copied into
//! profiles whose Minecraft version it supports.

use crate::modrinth;
use crate::net::Net;
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile};
use anyhow::Result;

pub const PROJECT_ID: &str = "mikraze:hud";
pub const VERSION: &str = "0.3.0";

/// (Minecraft version, jar bytes)
const BUILDS: &[(&str, &[u8])] = &[("1.21.11", include_bytes!("../../hud-mod/dist/mikraze-hud-1.21.11.jar"))];

pub fn supports(mc: &str) -> bool {
    BUILDS.iter().any(|(v, _)| *v == mc)
}

fn file_name(mc: &str) -> String {
    format!("mikraze-hud-{VERSION}+mc{mc}.jar")
}

/// Adds the HUD mod (and Fabric API, which it needs) to a profile, or refreshes its jar after a
/// Mikraze update. Does nothing if the version isn't supported or the user removed it.
pub async fn ensure(net: &Net, paths: &Paths, profile: &mut Profile) -> Result<bool> {
    let Some((_, jar)) = BUILDS.iter().find(|(v, _)| *v == profile.mc_version) else { return Ok(false) };
    if profile.hud_opt_out {
        return Ok(false);
    }
    let name = file_name(&profile.mc_version);
    let existing = profile.content.iter().position(|c| c.project_id == PROJECT_ID);
    let enabled = existing.map(|i| profile.content[i].enabled).unwrap_or(true);
    if let Some(i) = existing {
        // Remove an older jar (different file name) before writing the new one.
        let old = profile.content_path(paths, &profile.content[i]);
        if profile.content[i].file_name != name {
            let _ = std::fs::remove_file(&old);
        }
        profile.content.remove(i);
    }
    let entry = ContentEntry {
        project_id: PROJECT_ID.into(),
        slug: "mikraze-hud".into(),
        title: "Mikraze HUD".into(),
        icon_url: None,
        version_id: VERSION.into(),
        version_number: VERSION.into(),
        file_name: name,
        kind: ContentKind::Mod,
        enabled,
        auto: true,
        dependency: false,
        incompatible: vec![],
    };
    let path = profile.content_path(paths, &entry);
    crate::paths::ensure_parent(&path)?;
    if std::fs::read(&path).map(|b| b != *jar).unwrap_or(true) {
        std::fs::write(&path, jar)?;
    }
    profile.content.push(entry);
    if !profile.content.iter().any(|c| c.slug == "fabric-api") {
        let _ = modrinth::install(net, paths, profile, "fabric-api", ContentKind::Mod, true).await;
    }
    profiles::save(paths, profile)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn installs_refreshes_and_respects_removal() {
        let tmp = std::env::temp_dir().join(format!("mikraze-hud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = Paths::new(&tmp);
        let net = Net::new().unwrap();
        let mut p = Profile::new("PvP", "1.21.11", "0.20.1", crate::profiles::Renderer::Auto, 4096);
        // Pretend Fabric API is already there so the test needs no network.
        p.content.push(ContentEntry {
            project_id: "P7dR8mSH".into(), slug: "fabric-api".into(), title: "Fabric API".into(), icon_url: None,
            version_id: "x".into(), version_number: "x".into(), file_name: "fabric-api.jar".into(),
            kind: ContentKind::Mod, enabled: true, auto: false, dependency: true, incompatible: vec![],
        });
        profiles::save(&paths, &p).unwrap();
        assert!(ensure(&net, &paths, &mut p).await.unwrap());
        let jar = paths.game_dir(&p.id).join("mods").join(file_name("1.21.11"));
        assert_eq!(std::fs::read(&jar).unwrap().len(), BUILDS[0].1.len());
        // A damaged jar gets replaced on the next launch.
        std::fs::write(&jar, b"broken").unwrap();
        ensure(&net, &paths, &mut p).await.unwrap();
        assert_eq!(std::fs::read(&jar).unwrap().len(), BUILDS[0].1.len());
        assert_eq!(p.content.iter().filter(|c| c.project_id == PROJECT_ID).count(), 1);
        // Removed by the user: stays removed.
        profiles::remove_content(&paths, &mut p, PROJECT_ID).unwrap();
        assert!(!ensure(&net, &paths, &mut p).await.unwrap());
        assert!(!jar.exists());
        // Other versions don't get it.
        let mut old = Profile::new("Old", "1.20.1", "0.16.0", crate::profiles::Renderer::Auto, 4096);
        assert!(!ensure(&net, &paths, &mut old).await.unwrap());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
