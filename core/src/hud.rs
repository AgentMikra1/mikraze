//! The Mikraze HUD mod (Right Shift menu). The jar is built into the launcher and copied into
//! profiles whose Minecraft version it supports.

use crate::net::Net;
use crate::paths::Paths;
use crate::profiles::{self, ContentEntry, ContentKind, Profile};
use anyhow::Result;

pub const PROJECT_ID: &str = "mikraze:hud";
pub const VERSION: &str = "0.10.0";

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
        // "Removed on purpose" only means: don't add it back. A HUD that is still installed and
        // turned on (e.g. the flag came from turning off an old duplicate copy) keeps updating.
        if !profile.content.iter().any(|c| c.project_id == PROJECT_ID && c.enabled) {
            return Ok(false);
        }
        profile.hud_opt_out = false;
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
    remove_leftovers(paths, profile);
    profiles::save(paths, profile)?;
    // The HUD needs Fabric API (added as a normal mod).
    let _ = crate::perf::ensure_fabric_api(net, paths, profile).await;
    Ok(true)
}

/// Deletes older copies of the HUD (other versions, on or off) so only the current one is left.
fn remove_leftovers(paths: &Paths, profile: &Profile) {
    let keep = file_name(&profile.mc_version);
    let keep_off = format!("{keep}.disabled");
    let dir = paths.game_dir(&profile.id).join("mods");
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("mikraze-hud-") && name != keep && name != keep_off {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// After a Mikraze update: bring the HUD up to date in every profile right away (not only when
/// a profile is launched from Mikraze, since Prism can start them too). Returns how many changed.
pub async fn refresh_all(net: &Net, paths: &Paths) -> usize {
    let mut changed = 0;
    for mut p in profiles::list(paths) {
        if !BUILDS.iter().any(|(v, _)| *v == p.mc_version) {
            continue;
        }
        let before = p.content.iter().find(|c| c.project_id == PROJECT_ID).map(|c| c.file_name.clone());
        if ensure(net, paths, &mut p).await.unwrap_or(false) && before.as_deref() != Some(&file_name(&p.mc_version)) {
            changed += 1;
        }
    }
    changed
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
        // Flagged as removed while an older copy is still installed and on: it still updates.
        let old_name = "mikraze-hud-0.3.0+mc1.21.11.jar";
        let old_jar = paths.game_dir(&p.id).join("mods").join(old_name);
        std::fs::write(&old_jar, b"old").unwrap();
        p.content.push(ContentEntry {
            project_id: PROJECT_ID.into(), slug: "mikraze-hud".into(), title: "Mikraze HUD".into(), icon_url: None,
            version_id: "0.3.0".into(), version_number: "0.3.0".into(), file_name: old_name.into(),
            kind: ContentKind::Mod, enabled: true, auto: true, dependency: false, incompatible: vec![],
        });
        assert!(p.hud_opt_out);
        assert!(ensure(&net, &paths, &mut p).await.unwrap());
        assert!(!old_jar.exists(), "old jar replaced");
        assert_eq!(std::fs::read(&jar).unwrap().len(), BUILDS[0].1.len());
        assert!(!p.hud_opt_out);
        // Old leftovers (other versions, on or off) are cleaned up.
        let left = paths.game_dir(&p.id).join("mods").join("mikraze-hud-0.1.0+mc1.21.11.jar.disabled");
        std::fs::write(&left, b"x").unwrap();
        assert_eq!(refresh_all(&net, &paths).await, 0, "already current");
        assert!(!left.exists(), "leftover removed");
        assert!(jar.exists());
        // Other versions don't get it.
        let mut old = Profile::new("Old", "1.20.1", "0.16.0", crate::profiles::Renderer::Auto, 4096);
        assert!(!ensure(&net, &paths, &mut old).await.unwrap());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
