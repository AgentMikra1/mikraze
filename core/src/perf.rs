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

/// Fabric API's Modrinth project id. Almost every Fabric mod needs it, so every Fabric profile
/// gets it as a normal mod (like other launchers do).
pub const FABRIC_API_ID: &str = "P7dR8mSH";

/// Makes sure Fabric API is in the profile, as a normal mod (not a boost). Skips it when you
/// removed it on purpose or a jar in the mods folder already is Fabric API (e.g. imported).
/// Returns true when it was added.
pub async fn ensure_fabric_api(net: &Net, paths: &Paths, profile: &mut Profile) -> Result<bool> {
    let is_fapi = |c: &crate::profiles::ContentEntry| c.project_id == FABRIC_API_ID || c.slug == "fabric-api";
    if let Some(c) = profile.content.iter_mut().find(|c| is_fapi(c)) {
        // Older Mikraze added it as a hidden dependency of the HUD: show it as a normal mod.
        if c.auto || c.dependency {
            c.auto = false;
            c.dependency = false;
            profiles::save(paths, profile)?;
        }
        return Ok(false);
    }
    if profile.fabric_api_opt_out {
        return Ok(false);
    }
    let on_disk = crate::compat::scan(paths, profile);
    if on_disk.iter().any(|i| i.meta.id == "fabric-api" || i.meta.provides.iter().any(|p| p == "fabric-api" || p == "fabric")) {
        return Ok(false);
    }
    modrinth::install(net, paths, profile, "fabric-api", ContentKind::Mod, true).await?;
    for c in profile.content.iter_mut().filter(|c| is_fapi(c)) {
        c.auto = false;
        c.dependency = false;
    }
    profiles::save(paths, profile)?;
    Ok(profile.content.iter().any(|c| is_fapi(c)))
}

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
    // Fabric API first: most mods (and the HUD) need it.
    report(reporter, "Adding Fabric API", 0, total);
    match ensure_fabric_api(net, paths, profile).await {
        Ok(true) => out.installed.push("Fabric API".into()),
        Ok(false) => {}
        Err(e) => out.skipped.push(modrinth::Skipped { name: "Fabric API".into(), reason: e.to_string() }),
    }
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

    fn jar(path: &std::path::Path, json: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        w.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, json.as_bytes()).unwrap();
        w.finish().unwrap();
    }

    #[tokio::test]
    async fn fabric_api_is_a_normal_mod_and_respects_removal() {
        let tmp = std::env::temp_dir().join(format!("mkz-fapi-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&tmp);
        let net = Net::new().unwrap();
        // Old Mikraze: added as a hidden HUD dependency -> becomes a normal mod, nothing downloaded.
        let mut p = Profile::new("A", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        let mut e = local("fabric-api-0.141.7.jar");
        e.project_id = FABRIC_API_ID.into();
        e.slug = "fabric-api".into();
        e.auto = true;
        e.dependency = true;
        p.content.push(e);
        assert!(!ensure_fabric_api(&net, &paths, &mut p).await.unwrap());
        let c = &p.content[0];
        assert!(!c.auto && !c.dependency);
        // Imported profile with a plain Fabric API jar: not added twice.
        let mut q = Profile::new("B", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        crate::profiles::save(&paths, &q).unwrap();
        jar(&paths.game_dir(&q.id).join("mods/fabric-api-0.141.7+1.21.11.jar"), r#"{"id":"fabric-api","version":"0.141.7"}"#);
        assert!(!ensure_fabric_api(&net, &paths, &mut q).await.unwrap());
        assert!(q.content.is_empty());
        // Removed on purpose: stays removed.
        let mut r = Profile::new("C", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        let mut e = local("fabric-api.jar");
        e.project_id = FABRIC_API_ID.into();
        e.slug = "fabric-api".into();
        r.content.push(e);
        crate::profiles::save(&paths, &r).unwrap();
        crate::profiles::remove_content(&paths, &mut r, FABRIC_API_ID).unwrap();
        assert!(r.fabric_api_opt_out);
        assert!(!ensure_fabric_api(&net, &paths, &mut r).await.unwrap());
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// Boosts on an imported profile, against a fake Modrinth (tests/fake_modrinth.py style).
    /// Runs only when MIKRAZE_TEST_MODRINTH is set.
    #[tokio::test]
    async fn boosts_skip_what_doesnt_fit_an_imported_profile() {
        if std::env::var("MIKRAZE_TEST_MODRINTH").is_err() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("mikraze-boost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = Paths::new(tmp.clone());
        let mut p = Profile::new("Imported", "1.20.1", "0.16.0", Renderer::OpenGl, 4096);
        let mods = paths.game_dir(&p.id).join("mods");
        // Plain jars from another launcher:
        jar(&mods.join("sodium-fabric-imported.jar"), r#"{"id":"sodium","version":"0.5.0","name":"Sodium"}"#);
        jar(&mods.join("radium.jar"), r#"{"id":"radium","version":"1.0","name":"Radium","breaks":{"lithium":"*"}}"#);
        // Same file name as the one Modrinth would download, but a different mod: must survive.
        jar(&mods.join("modernfix-1.0.0.jar"), r#"{"id":"someone-elses","version":"9","name":"Other"}"#);
        for name in ["sodium-fabric-imported.jar", "radium.jar", "modernfix-1.0.0.jar"] {
            p.content.push(local(name));
        }
        // Two mods the import identified on Modrinth (no incompatibility info yet).
        for (pid, vid) in [("PX", "VX"), ("PY", "VY")] {
            let mut e = local(pid);
            e.project_id = pid.into();
            e.version_id = vid.into();
            e.file_name = format!("{pid}.jar");
            jar(&mods.join(&e.file_name), &format!(r#"{{"id":"{}","version":"1"}}"#, pid.to_lowercase()));
            p.content.push(e);
        }
        profiles::save(&paths, &p).unwrap();

        let net = Net::new().unwrap();
        let reporter: Reporter = std::sync::Arc::new(|_| {});
        let rep = apply(&net, &paths, &mut p, false, &reporter).await.unwrap();
        let skipped: std::collections::HashMap<String, String> = rep.skipped.iter().map(|s| (s.name.to_lowercase(), s.reason.clone())).collect();
        println!("installed {:?}\nskipped {:?}", rep.installed, skipped);

        assert!(skipped["sodium"].contains("already in this profile (sodium-fabric-imported.jar)"));
        assert!(skipped["lithium"].contains("crashes together with Radium"));
        assert!(skipped["entityculling"].contains("doesn't work together"));
        assert!(skipped["moreculling"].contains("doesn't work together"));
        assert!(skipped["modernfix"].contains("already there"));
        let mut got = rep.installed.clone();
        got.sort();
        assert_eq!(got, vec!["Ferrite-Core", "Immediatelyfast", "Scalablelux"]);

        // The imported jars are untouched, nothing half-downloaded is left in the mods folder.
        let files: std::collections::BTreeSet<String> = std::fs::read_dir(&mods).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        for f in ["sodium-fabric-imported.jar", "radium.jar", "modernfix-1.0.0.jar", "ferrite-core-1.0.0.jar", "scalablelux-1.0.0.jar", "immediatelyfast-1.0.0.jar"] {
            assert!(files.contains(f), "{f} missing: {files:?}");
        }
        assert!(!files.iter().any(|f| f.starts_with("sodium-1") || f.starts_with("lithium") || f.starts_with("entityculling") || f.starts_with("moreculling")));
        assert_eq!(crate::compat::read_jar(&mods.join("modernfix-1.0.0.jar")).unwrap().id, "someone-elses");
        // Imported Modrinth mods now carry their incompatibilities.
        assert_eq!(p.content.iter().find(|c| c.project_id == "PY").unwrap().incompatible, vec!["MOR"]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A shader pack lands in shaderpacks and brings Iris; Sodium that's already there as an
    /// imported jar is not added twice. Runs only when MIKRAZE_TEST_MODRINTH is set.
    #[tokio::test]
    async fn shader_brings_iris_once() {
        if std::env::var("MIKRAZE_TEST_MODRINTH").is_err() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("mikraze-shader-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = Paths::new(tmp.clone());
        let mut p = Profile::new("S", "1.21.11", "0.20.1", Renderer::OpenGl, 4096);
        let game = paths.game_dir(&p.id);
        jar(&game.join("mods/sodium-imported.jar"), r#"{"id":"sodium","version":"0.8.0","name":"Sodium"}"#);
        p.content.push(local("sodium-imported.jar"));
        let net = Net::new().unwrap();
        let mut rep = modrinth::install(&net, &paths, &mut p, "complementary-reimagined", ContentKind::Shader, false).await.unwrap();
        let iris = modrinth::ensure_iris(&net, &paths, &mut p).await;
        rep.installed.extend(iris.installed);
        println!("{:?}", rep);
        assert!(game.join("shaderpacks/complementary-reimagined-1.0.0.zip").exists());
        assert!(game.join("mods/iris-1.0.0.jar").exists());
        assert!(!game.join("mods/sodium-1.0.0.jar").exists(), "Sodium already there as an imported jar");
        assert_eq!(rep.installed, vec!["Complementary-Reimagined", "Iris"]);
        assert!(p.content.iter().any(|c| c.kind == ContentKind::Shader));
        // Second pack: Iris is already there, nothing else added.
        assert!(modrinth::ensure_iris(&net, &paths, &mut p).await.installed.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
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
