//! Skins for the account switcher.
//!
//! Online accounts (Prism or our own Microsoft login) use their real skin: the address Prism already
//! saved, or the public Mojang profile. Offline accounts get the same default skin Minecraft gives
//! them in game (picked from the UUID), read out of an installed Minecraft jar.
//! Skins are cached in `cache/skins/` so the switcher also works offline.

use crate::net::Net;
use crate::paths::Paths;
use anyhow::{anyhow, Result};
use base64::Engine;
use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;

const SESSION: &str = "https://sessionserver.mojang.com/session/minecraft/profile/";
/// Refresh online skins after this long.
const MAX_AGE_SECS: u64 = 3600;

/// Vanilla's default skins, in the same order as `DefaultPlayerSkin`.
const DEFAULT_SKINS: [&str; 18] = [
    "slim/alex", "slim/ari", "slim/efe", "slim/kai", "slim/makena", "slim/noor", "slim/steve", "slim/sunny", "slim/zuri",
    "wide/alex", "wide/ari", "wide/efe", "wide/kai", "wide/makena", "wide/noor", "wide/steve", "wide/sunny", "wide/zuri",
];

#[derive(Debug, Clone, Serialize)]
pub struct Skin {
    /// `data:image/png;base64,...` of the full 64×64 skin; the UI cuts the face out.
    pub data_url: String,
    /// "steve" for a default skin, empty for a custom one.
    pub default_name: String,
}

/// Java's `UUID.hashCode()` for a UUID written as 32 hex digits.
pub fn java_uuid_hash(uuid_hex: &str) -> Option<i32> {
    let hex = uuid_hex.replace('-', "");
    if hex.len() != 32 {
        return None;
    }
    let msb = u64::from_str_radix(&hex[..16], 16).ok()?;
    let lsb = u64::from_str_radix(&hex[16..], 16).ok()?;
    let hilo = msb ^ lsb;
    Some(((hilo >> 32) as i32) ^ (hilo as i32))
}

/// Which default skin Minecraft shows for this UUID (e.g. "wide/steve").
pub fn default_skin_for(uuid_hex: &str) -> &'static str {
    let h = java_uuid_hash(uuid_hex).unwrap_or(0);
    DEFAULT_SKINS[h.rem_euclid(DEFAULT_SKINS.len() as i32) as usize]
}

fn cache_dir(paths: &Paths) -> PathBuf {
    paths.root.join("cache").join("skins")
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn is_png(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
}

fn fresh(path: &PathBuf) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|age| age.as_secs() < MAX_AGE_SECS)
        .unwrap_or(false)
}

/// Finds the skin address from the public Mojang profile.
async fn skin_url_from_mojang(net: &Net, uuid: &str) -> Result<String> {
    let v: serde_json::Value = net.get_json(&format!("{SESSION}{uuid}")).await?;
    for p in v["properties"].as_array().into_iter().flatten() {
        if p["name"] == "textures" {
            let raw = base64::engine::general_purpose::STANDARD.decode(p["value"].as_str().unwrap_or_default())?;
            let t: serde_json::Value = serde_json::from_slice(&raw)?;
            if let Some(u) = t["textures"]["SKIN"]["url"].as_str() {
                return Ok(u.to_string());
            }
        }
    }
    Err(anyhow!("this account has no custom skin"))
}

/// The real skin of an online account (cached).
pub async fn online_skin(net: &Net, paths: &Paths, uuid: &str, known_url: Option<&str>) -> Result<Skin> {
    let uuid = uuid.replace('-', "").to_lowercase();
    if uuid.len() != 32 || !uuid.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(anyhow!("bad uuid"));
    }
    let file = cache_dir(paths).join(format!("{uuid}.png"));
    if fresh(&file) {
        if let Ok(b) = std::fs::read(&file) {
            return Ok(Skin { data_url: data_url(&b), default_name: String::new() });
        }
    }
    let fetched: Result<Vec<u8>> = async {
        let url = match known_url {
            Some(u) => u.to_string(),
            None => skin_url_from_mojang(net, &uuid).await?,
        };
        // Skins are served over plain http by Mojang; https works too.
        let url = url.replacen("http://", "https://", 1);
        if !url.starts_with("https://textures.minecraft.net/") {
            return Err(anyhow!("unexpected skin address"));
        }
        let b = net.client.get(&url).send().await?.error_for_status()?.bytes().await?.to_vec();
        if !is_png(&b) {
            return Err(anyhow!("not a png"));
        }
        Ok(b)
    }
    .await;
    match fetched {
        Ok(b) => {
            let _ = std::fs::create_dir_all(cache_dir(paths));
            let _ = std::fs::write(&file, &b);
            Ok(Skin { data_url: data_url(&b), default_name: String::new() })
        }
        // No internet or no custom skin: use the old cached copy, else the default skin.
        Err(e) => match std::fs::read(&file) {
            Ok(b) => Ok(Skin { data_url: data_url(&b), default_name: String::new() }),
            Err(_) => default_skin(paths, &uuid).ok_or(e),
        },
    }
}

/// The default skin Minecraft gives this UUID, read from an installed Minecraft jar.
pub fn default_skin(paths: &Paths, uuid: &str) -> Option<Skin> {
    let which = default_skin_for(uuid);
    let name = which.rsplit('/').next().unwrap_or("steve").to_string();
    let cached = cache_dir(paths).join("default").join(format!("{}.png", which.replace('/', "-")));
    if let Ok(b) = std::fs::read(&cached) {
        return Some(Skin { data_url: data_url(&b), default_name: name });
    }
    let entry = format!("assets/minecraft/textures/entity/player/{which}.png");
    let bytes = installed_jars(paths).into_iter().find_map(|jar| read_zip_entry(&jar, &entry))?;
    let _ = crate::paths::ensure_parent(&cached);
    let _ = std::fs::write(&cached, &bytes);
    Some(Skin { data_url: data_url(&bytes), default_name: name })
}

/// Client jars in `versions/`, newest first (default skins exist since 1.19.3).
fn installed_jars(paths: &Paths) -> Vec<PathBuf> {
    let mut jars: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(paths.versions())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let id = d.file_name().to_string_lossy().into_owned();
            let jar = d.path().join(format!("{id}.jar"));
            let t = std::fs::metadata(&jar).and_then(|m| m.modified()).ok()?;
            Some((t, jar))
        })
        .collect();
    jars.sort_by(|a, b| b.0.cmp(&a.0));
    jars.into_iter().map(|(_, p)| p).collect()
}

fn read_zip_entry(jar: &PathBuf, entry: &str) -> Option<Vec<u8>> {
    let f = std::fs::File::open(jar).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name(entry).ok()?;
    let mut out = Vec::with_capacity(e.size() as usize);
    e.read_to_end(&mut out).ok()?;
    is_png(&out).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_hash_matches_java() {
        // java.util.UUID.fromString("b50ad385-829d-3141-a216-7e7d7539ba7f").hashCode() == -524802362
        assert_eq!(java_uuid_hash("b50ad385829d3141a2167e7d7539ba7f"), Some(-524802362));
        assert_eq!(java_uuid_hash("nope"), None);
    }

    #[test]
    fn default_skin_reads_from_jar() {
        let dir = std::env::temp_dir().join(format!("mkz-skin-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        let vdir = paths.version_dir("1.21.11");
        std::fs::create_dir_all(&vdir).unwrap();
        let mut w = zip::ZipWriter::new(std::fs::File::create(vdir.join("1.21.11.jar")).unwrap());
        for s in DEFAULT_SKINS {
            w.start_file(format!("assets/minecraft/textures/entity/player/{s}.png"), zip::write::SimpleFileOptions::default()).unwrap();
            let mut bytes = b"\x89PNG".to_vec();
            bytes.extend_from_slice(s.as_bytes());
            std::io::Write::write_all(&mut w, &bytes).unwrap();
        }
        w.finish().unwrap();
        let skin = default_skin(&paths, "b50ad385829d3141a2167e7d7539ba7f").expect("skin");
        assert!(skin.data_url.starts_with("data:image/png;base64,"));
        let which = default_skin_for("b50ad385829d3141a2167e7d7539ba7f");
        assert_eq!(skin.default_name, which.rsplit('/').next().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }
}
