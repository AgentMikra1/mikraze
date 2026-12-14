//! Mojang's version files: game jar, libraries, assets, natives and the bundled Java runtime.

use crate::net::{DlItem, Net};
use crate::paths::Paths;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const JAVA_RUNTIMES: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
pub const ASSET_HOST: &str = "https://resources.download.minecraft.net";
pub const DEFAULT_MAVEN: &str = "https://libraries.minecraft.net/";

// ---------- version manifest ----------

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: Option<String>,
}

// ---------- version json ----------

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "inheritsFrom", skip_serializing_if = "Option::is_none")]
    pub inherits_from: Option<String>,
    #[serde(rename = "mainClass", skip_serializing_if = "Option::is_none")]
    pub main_class: Option<String>,
    #[serde(rename = "assetIndex", skip_serializing_if = "Option::is_none")]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assets: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloads: Option<VersionDownloads>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Arguments>,
    #[serde(rename = "javaVersion", skip_serializing_if = "Option::is_none")]
    pub java_version: Option<JavaVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logging: Option<Logging>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VersionDownloads {
    pub client: Option<Artifact>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Value>,
    #[serde(default)]
    pub jvm: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JavaVersion {
    pub component: String,
    #[serde(rename = "majorVersion")]
    pub major_version: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LogFile,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LogFile {
    pub id: String,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Library {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloads: Option<LibDownloads>,
    /// Maven repository base (Fabric-style libraries).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<Rule>>,
    /// Old-style natives: os name -> classifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub natives: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LibDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Artifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

// ---------- platform ----------

pub fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "osx",
        _ => "linux",
    }
}

pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

pub fn classpath_separator() -> &'static str {
    if cfg!(windows) {
        ";"
    } else {
        ":"
    }
}

/// Mojang's rule system: the last rule that matches decides. No rules = allowed.
/// Features (demo mode, custom resolution, quick play) are all treated as off.
pub fn rules_allow(rules: Option<&Vec<Rule>>) -> bool {
    let Some(rules) = rules else { return true };
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let mut matches = true;
        if let Some(os) = &rule.os {
            if let Some(name) = &os.name {
                if name != os_name() {
                    matches = false;
                }
            }
            if let Some(a) = &os.arch {
                let is_x86 = arch() == "x86";
                if a == "x86" && !is_x86 {
                    matches = false;
                }
            }
        }
        if let Some(features) = &rule.features {
            if features.values().any(|v| *v) {
                matches = false;
            }
        }
        if matches {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// "group:artifact:version[:classifier][@ext]" -> "group/path/artifact/version/artifact-version[-classifier].ext"
pub fn maven_path(name: &str) -> Result<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        bail!("bad library name {name}");
    }
    let group = parts[0].replace('.', "/");
    let (artifact, version) = (parts[1], parts[2]);
    let file = match parts.get(3) {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Ok(format!("{group}/{artifact}/{version}/{file}"))
}

/// Identity used to de-duplicate libraries: group:artifact[:classifier] (version ignored).
fn lib_key(name: &str) -> String {
    let coords = name.split('@').next().unwrap_or(name);
    let p: Vec<&str> = coords.split(':').collect();
    match p.len() {
        0..=2 => coords.to_string(),
        3 => format!("{}:{}", p[0], p[1]),
        _ => format!("{}:{}:{}", p[0], p[1], p[3]),
    }
}

/// Native classifiers we should use on this machine. LWJGL ships x64, x86 and arm64
/// jars side by side; using the wrong one breaks native extraction.
fn native_classifier_fits(classifier: &str) -> bool {
    let is_arm = arch() == "aarch64";
    if classifier.ends_with("-arm64") || classifier.ends_with("-aarch_64") {
        return is_arm;
    }
    if classifier.ends_with("-x86") {
        return arch() == "x86";
    }
    !is_arm
}

/// Puts a loader profile (Fabric) on top of the vanilla version it inherits from.
pub fn merge(child: VersionJson, parent: VersionJson) -> VersionJson {
    let mut seen = HashSet::new();
    let mut libraries = Vec::new();
    for lib in child.libraries.into_iter().chain(parent.libraries) {
        if seen.insert(lib_key(&lib.name)) {
            libraries.push(lib);
        }
    }
    let mut args = parent.arguments.unwrap_or_default();
    if let Some(c) = child.arguments {
        args.jvm.extend(c.jvm);
        args.game.extend(c.game);
    }
    VersionJson {
        id: child.id,
        inherits_from: None,
        main_class: child.main_class.or(parent.main_class),
        asset_index: child.asset_index.or(parent.asset_index),
        assets: child.assets.or(parent.assets),
        downloads: parent.downloads,
        libraries,
        arguments: Some(args),
        java_version: child.java_version.or(parent.java_version),
        logging: parent.logging,
        kind: parent.kind,
    }
}

/// What to download for the libraries, and what goes on the classpath.
pub struct LibraryPlan {
    pub downloads: Vec<DlItem>,
    pub classpath: Vec<PathBuf>,
    /// Jars whose .dll/.so/.dylib files get unpacked into the natives folder.
    pub native_jars: Vec<PathBuf>,
}

pub fn plan_libraries(v: &VersionJson, paths: &Paths) -> Result<LibraryPlan> {
    let mut plan = LibraryPlan { downloads: vec![], classpath: vec![], native_jars: vec![] };
    let libdir = paths.libraries();
    for lib in &v.libraries {
        if !rules_allow(lib.rules.as_ref()) {
            continue;
        }
        let parts: Vec<&str> = lib.name.split(':').collect();
        let classifier = parts.get(3).copied().unwrap_or("");
        let is_new_native = classifier.starts_with("natives-");
        if is_new_native && !native_classifier_fits(classifier) {
            continue;
        }

        // Main artifact.
        let main: Option<(String, Option<String>, String)> =
            match lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
                Some(a) => {
                    let rel = match &a.path {
                        Some(p) => p.clone(),
                        None => maven_path(&lib.name)?,
                    };
                    Some((a.url.clone(), a.sha1.clone(), rel))
                }
                None if lib.downloads.as_ref().and_then(|d| d.classifiers.as_ref()).is_some() => None,
                None => {
                    let rel = maven_path(&lib.name)?;
                    let mut base = lib.url.clone().unwrap_or_else(|| DEFAULT_MAVEN.to_string());
                    if !base.ends_with('/') {
                        base.push('/');
                    }
                    Some((format!("{base}{rel}"), lib.sha1.clone(), rel))
                }
            };
        if let Some((url, sha1, rel)) = main {
            if !url.is_empty() {
                let path = libdir.join(&rel);
                plan.downloads.push(DlItem { url, path: path.clone(), sha1, executable: false });
                if is_new_native {
                    plan.native_jars.push(path.clone());
                }
                plan.classpath.push(path);
            }
        }

        // Old-style natives (only used by very old versions, kept for safety).
        if let Some(natives) = &lib.natives {
            if let Some(key) = natives.get(os_name()) {
                let key = key.replace("${arch}", if arch() == "x86" { "32" } else { "64" });
                if let Some(a) = lib
                    .downloads
                    .as_ref()
                    .and_then(|d| d.classifiers.as_ref())
                    .and_then(|c| c.get(&key))
                {
                    let rel = a.path.clone().unwrap_or(maven_path(&format!("{}:{key}", lib.name))?);
                    let path = libdir.join(rel);
                    plan.downloads.push(DlItem { url: a.url.clone(), path: path.clone(), sha1: a.sha1.clone(), executable: false });
                    plan.native_jars.push(path);
                }
            }
        }
    }
    Ok(plan)
}

/// Unpacks native libraries (lwjgl.dll etc.) into a flat folder for java.library.path.
pub fn extract_natives(jars: &[PathBuf], dest: &std::path::Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest)?;
    for jar in jars {
        let file = std::fs::File::open(jar).with_context(|| format!("open {}", jar.display()))?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().to_string();
            if entry.is_dir() || name.starts_with("META-INF") {
                continue;
            }
            let lower = name.to_lowercase();
            if !(lower.ends_with(".dll") || lower.ends_with(".so") || lower.ends_with(".dylib") || lower.ends_with(".jnilib")) {
                continue;
            }
            let fname = name.rsplit('/').next().unwrap_or(&name);
            let mut out = std::fs::File::create(dest.join(fname))?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(())
}

// ---------- assets ----------

#[derive(Debug, Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
}

pub async fn plan_assets(net: &Net, v: &VersionJson, paths: &Paths) -> Result<Vec<DlItem>> {
    let idx = v.asset_index.as_ref().ok_or_else(|| anyhow!("version has no asset index"))?;
    let index_path = paths.assets().join("indexes").join(format!("{}.json", idx.id));
    net.download(&DlItem { url: idx.url.clone(), path: index_path.clone(), sha1: idx.sha1.clone(), executable: false })
        .await?;
    let index: AssetIndex = serde_json::from_slice(&tokio::fs::read(&index_path).await?)?;
    let objects = paths.assets().join("objects");
    let mut out = Vec::with_capacity(index.objects.len());
    let mut seen = HashSet::new();
    for obj in index.objects.values() {
        if !seen.insert(obj.hash.clone()) {
            continue;
        }
        let prefix = &obj.hash[..2];
        out.push(DlItem {
            url: format!("{ASSET_HOST}/{prefix}/{}", obj.hash),
            path: objects.join(prefix).join(&obj.hash),
            sha1: Some(obj.hash.clone()),
            executable: false,
        });
    }
    Ok(out)
}

// ---------- Java runtime ----------

#[derive(Debug, Deserialize)]
struct RuntimeEntry {
    manifest: RuntimeManifestRef,
}

#[derive(Debug, Deserialize)]
struct RuntimeManifestRef {
    url: String,
    sha1: String,
}

#[derive(Debug, Deserialize)]
struct RuntimeManifest {
    files: HashMap<String, RuntimeFile>,
}

#[derive(Debug, Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    executable: bool,
    downloads: Option<RuntimeDownloads>,
}

#[derive(Debug, Deserialize)]
struct RuntimeDownloads {
    raw: RawDownload,
}

#[derive(Debug, Deserialize)]
struct RawDownload {
    url: String,
    sha1: String,
}

fn runtime_platform() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, arch()) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        ("linux", "x86_64") => "linux",
        ("linux", "x86") => "linux-i386",
        ("macos", "x86_64") => "mac-os",
        ("macos", "aarch64") => "mac-os-arm64",
        (os, a) => bail!("no bundled Java for {os}/{a}"),
    })
}

pub fn java_executable(runtime_dir: &std::path::Path) -> PathBuf {
    if cfg!(windows) {
        runtime_dir.join("bin").join("javaw.exe")
    } else if cfg!(target_os = "macos") {
        runtime_dir.join("jre.bundle/Contents/Home/bin/java")
    } else {
        runtime_dir.join("bin").join("java")
    }
}

/// Makes sure Mojang's Java for this version is installed. Returns the java executable.
pub async fn ensure_java<F>(net: &Net, paths: &Paths, component: &str, on_progress: F) -> Result<PathBuf>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let dir = paths.runtimes().join(component);
    let marker = dir.join(".mikra-complete");
    let exe = java_executable(&dir);
    if marker.exists() && exe.exists() {
        return Ok(exe);
    }
    let all: HashMap<String, HashMap<String, Vec<RuntimeEntry>>> = net.get_json(JAVA_RUNTIMES).await?;
    let platform = runtime_platform()?;
    let entry = all
        .get(platform)
        .and_then(|p| p.get(component))
        .and_then(|v| v.first())
        .ok_or_else(|| anyhow!("Mojang has no Java '{component}' for {platform}"))?;
    let manifest: RuntimeManifest = net.get_json(&entry.manifest.url).await?;
    let mut items = vec![];
    for (rel, f) in &manifest.files {
        let path = dir.join(rel);
        match f.kind.as_str() {
            "directory" => std::fs::create_dir_all(&path)?,
            "file" => {
                if let Some(d) = &f.downloads {
                    items.push(DlItem { url: d.raw.url.clone(), path, sha1: Some(d.raw.sha1.clone()), executable: f.executable });
                }
            }
            _ => {} // symlinks: not needed to run java
        }
    }
    net.download_all(items, on_progress).await?;
    std::fs::write(&marker, &entry.manifest.sha1)?;
    if !exe.exists() {
        bail!("Java installed but {} is missing", exe.display());
    }
    Ok(exe)
}

/// Fetches the vanilla version json (falls back to the cached copy when offline).
pub async fn vanilla_version(net: &Net, paths: &Paths, mc: &str) -> Result<VersionJson> {
    let path = paths.version_dir(mc).join(format!("{mc}.json"));
    match net.get_json::<Manifest>(VERSION_MANIFEST).await {
        Ok(manifest) => {
            let entry = manifest
                .versions
                .iter()
                .find(|v| v.id == mc)
                .ok_or_else(|| anyhow!("Minecraft {mc} doesn't exist"))?;
            net.download(&DlItem { url: entry.url.clone(), path: path.clone(), sha1: entry.sha1.clone(), executable: false })
                .await?;
        }
        Err(e) if path.exists() => {
            eprintln!("offline, using cached {mc}.json: {e}");
        }
        Err(e) => return Err(e),
    }
    Ok(serde_json::from_slice(&tokio::fs::read(&path).await?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.9").unwrap(),
            "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar"
        );
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
    }

    #[test]
    fn rules() {
        let r: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow","os":{"name":"nope"}}]"#).unwrap();
        assert!(!rules_allow(Some(&r)));
        let r: Vec<Rule> = serde_json::from_str(&format!(r#"[{{"action":"allow","os":{{"name":"{}"}}}}]"#, os_name())).unwrap();
        assert!(rules_allow(Some(&r)));
        let r: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"nope"}}]"#).unwrap();
        assert!(rules_allow(Some(&r)));
        let r: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#).unwrap();
        assert!(!rules_allow(Some(&r)));
        assert!(rules_allow(None));
    }

    #[test]
    fn merge_prefers_loader_libraries() {
        let parent: VersionJson = serde_json::from_str(r#"{"id":"1.21.11","mainClass":"net.minecraft.client.main.Main",
            "libraries":[{"name":"org.ow2.asm:asm:9.1","downloads":{"artifact":{"path":"x","url":"u","sha1":"s"}}},
                         {"name":"com.mojang:brigadier:1.0"}],
            "arguments":{"game":["--username","${auth_player_name}"],"jvm":["-cp","${classpath}"]}}"#).unwrap();
        let child: VersionJson = serde_json::from_str(r#"{"id":"fabric-loader-0.16-1.21.11","inheritsFrom":"1.21.11",
            "mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries":[{"name":"org.ow2.asm:asm:9.8","url":"https://maven.fabricmc.net/"}],
            "arguments":{"game":[],"jvm":["-DFabricMcEmu= net.minecraft.client.main.Main "]}}"#).unwrap();
        let m = merge(child, parent);
        assert_eq!(m.main_class.unwrap(), "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(m.libraries.len(), 2);
        assert_eq!(m.libraries[0].name, "org.ow2.asm:asm:9.8");
        assert_eq!(m.arguments.as_ref().unwrap().jvm.len(), 3);
    }
}
