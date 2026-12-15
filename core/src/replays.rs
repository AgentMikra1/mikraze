//! Finds Flashback and ReplayMod recordings and reads their name, length and thumbnail.

use crate::paths::Paths;
use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ReplayKind {
    Flashback,
    ReplayMod,
}

#[derive(Debug, Clone, Serialize)]
pub struct Replay {
    pub path: String,
    pub kind: ReplayKind,
    pub name: String,
    pub file_name: String,
    /// Where it lives: a Mikraze profile, or another launcher's instance.
    pub source: String,
    pub profile_id: Option<String>,
    pub size: u64,
    pub modified: u64,
    pub duration_secs: Option<u64>,
    pub world: Option<String>,
    pub mc_version: Option<String>,
}

/// An exported replay video (Flashback export / ReplayMod render), playable in the launcher.
#[derive(Debug, Clone, Serialize)]
pub struct Video {
    pub path: String,
    pub name: String,
    pub file_name: String,
    pub source: String,
    pub profile_id: Option<String>,
    pub size: u64,
    pub modified: u64,
    /// Where the in-launcher player streams it from (filled in by the launcher).
    pub url: String,
}

/// Video types WebView2 plays.
pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "webm", "mov"];

/// Folders inside a game folder where Flashback and ReplayMod put exported videos.
const VIDEO_DIRS: &[&str] = &["replay_videos", "flashback/exports", "flashback/export", "flashback/videos", "flashback/renders", "exports", "videos", "renders"];

pub fn is_video(p: &Path) -> bool {
    p.extension().map(|e| VIDEO_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// Video files in `dir` (and up to `depth` folders below it).
pub fn videos_in(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_type().map(|t| t.is_symlink()).unwrap_or(true) {
            continue;
        }
        if p.is_dir() && depth > 0 {
            videos_in(&p, depth - 1, out);
        } else if p.is_file() && is_video(&p) {
            out.push(p);
        }
    }
}

/// Exported videos inside one game folder.
pub fn find_videos(game_dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for d in VIDEO_DIRS {
        videos_in(&game_dir.join(d), 2, &mut out);
    }
    out
}

/// Folders in the user's Videos folder that look like Minecraft/replay exports.
pub fn videos_folder_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else { return vec![] };
    let vids = PathBuf::from(home).join("Videos");
    std::fs::read_dir(&vids)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            ["flashback", "replay", "minecraft", "mikraze"].iter().any(|k| n.contains(k))
        })
        .map(|e| e.path())
        .collect()
}

pub fn read_video(path: &Path, source: &str, profile_id: Option<String>) -> Video {
    let meta = std::fs::metadata(path).ok();
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Video {
        path: path.to_string_lossy().into_owned(),
        name: stem.replace(['_', '-'], " "),
        file_name,
        source: source.to_string(),
        profile_id,
        url: String::new(),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0),
    }
}

/// All replay files inside one game folder.
pub fn find_files(game_dir: &Path) -> Vec<(PathBuf, ReplayKind)> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(game_dir.join("replay_recordings")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("mcpr")).unwrap_or(false) {
                out.push((p, ReplayKind::ReplayMod));
            }
        }
    }
    // Flashback: flashback/replays/*.zip, plus sub-folders like clips/.
    fn walk(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, ReplayKind)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 3 {
                walk(&p, depth + 1, out);
            } else if p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false) {
                out.push((p, ReplayKind::Flashback));
            }
        }
    }
    walk(&game_dir.join("flashback").join("replays"), 0, &mut out);
    out
}

fn open_zip(path: &Path) -> Option<zip::ZipArchive<std::fs::File>> {
    zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()
}

fn read_entry(z: &mut zip::ZipArchive<std::fs::File>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let e = z.by_name(name).ok()?;
    let mut buf = vec![];
    e.take(limit).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Reads one replay's metadata. Never fails: unreadable files still show up with their file name.
pub fn read(path: &Path, kind: ReplayKind, source: &str, profile_id: Option<String>) -> Replay {
    let meta = std::fs::metadata(path).ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut r = Replay {
        path: path.to_string_lossy().to_string(),
        kind: kind.clone(),
        name: stem(path),
        file_name: path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        source: source.to_string(),
        profile_id,
        size: meta.map(|m| m.len()).unwrap_or(0),
        modified,
        duration_secs: None,
        world: None,
        mc_version: None,
    };
    let Some(mut z) = open_zip(path) else { return r };
    match kind {
        ReplayKind::ReplayMod => {
            if let Some(v) = read_entry(&mut z, "metaData.json", 1 << 20).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                r.duration_secs = v["duration"].as_u64().map(|ms| ms / 1000);
                r.world = v["serverName"].as_str().filter(|s| !s.is_empty()).map(String::from);
                r.mc_version = v["mcversion"].as_str().map(String::from);
            }
        }
        ReplayKind::Flashback => {
            if let Some(v) = read_entry(&mut z, "metadata.json", 1 << 20).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                if let Some(n) = v["name"].as_str().filter(|s| !s.trim().is_empty()) {
                    r.name = n.to_string();
                }
                r.world = v["world_name"].as_str().filter(|s| !s.is_empty()).map(String::from);
                r.mc_version = v["version_string"].as_str().map(String::from);
                r.duration_secs = v["total_ticks"].as_u64().map(|t| t / 20);
            }
        }
    }
    r
}

/// Thumbnail as a data URL, cached on disk so it's only unpacked once.
pub fn thumbnail(paths: &Paths, path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let key = hex::encode(&Sha1::digest(format!("{}|{}|{}", path.display(), meta.len(), mtime).as_bytes())[..10]);
    let cache_dir = paths.root.join("cache").join("thumbs");
    for (ext, mime) in [("jpg", "image/jpeg"), ("png", "image/png")] {
        if let Ok(b) = std::fs::read(cache_dir.join(format!("{key}.{ext}"))) {
            return Some(data_url(mime, &b));
        }
    }
    if cache_dir.join(format!("{key}.none")).exists() {
        return None;
    }
    let found = extract_thumb(path);
    let _ = std::fs::create_dir_all(&cache_dir);
    match found {
        Some((bytes, mime)) => {
            let ext = if mime == "image/png" { "png" } else { "jpg" };
            let _ = std::fs::write(cache_dir.join(format!("{key}.{ext}")), &bytes);
            Some(data_url(mime, &bytes))
        }
        None => {
            let _ = std::fs::write(cache_dir.join(format!("{key}.none")), b"");
            None
        }
    }
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn sniff(bytes: &[u8]) -> Option<(&[u8], &'static str)> {
    // ReplayMod puts 7 "magic" bytes in front of the JPEG, so look for the real image start.
    let jpeg = bytes.windows(3).take(64).position(|w| w == [0xFF, 0xD8, 0xFF]);
    if let Some(i) = jpeg {
        return Some((&bytes[i..], "image/jpeg"));
    }
    if bytes.starts_with(b"\x89PNG") {
        return Some((bytes, "image/png"));
    }
    None
}

fn extract_thumb(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let mut z = open_zip(path)?;
    let mut names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|e| e.name().to_string())).collect();
    // Known names first, then any image in the archive.
    names.sort_by_key(|n| {
        let l = n.to_lowercase();
        match () {
            _ if l == "thumb" || l == "icon.png" || l == "thumbnail.png" => 0,
            _ if l.contains("thumb") || l.contains("icon") => 1,
            _ if l.ends_with(".png") || l.ends_with(".jpg") || l.ends_with(".jpeg") => 2,
            _ => 9,
        }
    });
    for n in names {
        let l = n.to_lowercase();
        if !(l == "thumb" || l.contains("thumb") || l.contains("icon") || l.ends_with(".png") || l.ends_with(".jpg") || l.ends_with(".jpeg")) {
            break;
        }
        if let Some(bytes) = read_entry(&mut z, &n, 8 << 20) {
            if let Some((img, mime)) = sniff(&bytes) {
                return Some((img.to_vec(), mime));
            }
        }
    }
    None
}

/// The replay mod a file belongs to.
pub fn kind_of(path: &Path) -> Option<ReplayKind> {
    match path.extension()?.to_string_lossy().to_lowercase().as_str() {
        "mcpr" => Some(ReplayKind::ReplayMod),
        "zip" => Some(ReplayKind::Flashback),
        _ => None,
    }
}

/// Asks the Mikraze HUD mod (on next game start) to open this replay in the editor.
pub fn write_open_request(game_dir: &Path, replay: &Path, kind: &ReplayKind) -> std::io::Result<()> {
    std::fs::create_dir_all(game_dir)?;
    let k = match kind {
        ReplayKind::Flashback => "flashback",
        ReplayKind::ReplayMod => "replaymod",
    };
    let body = serde_json::json!({ "kind": k, "path": replay.to_string_lossy() });
    std::fs::write(game_dir.join("mikraze-open-replay.json"), body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, b) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn reads_both_formats() {
        let tmp = std::env::temp_dir().join(format!("mikraze-replays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        let mut thumb = vec![0, 1, 1, 2, 3, 5, 8];
        thumb.extend_from_slice(&jpeg);
        make_zip(
            &tmp.join("replay_recordings/Bedwars clutch.mcpr"),
            &[("metaData.json", br#"{"serverName":"hypixel.net","duration":95000,"mcversion":"1.21.11"}"#), ("thumb", &thumb)],
        );
        make_zip(
            &tmp.join("flashback/replays/clips/2026-12-12.zip"),
            &[("metadata.json", br#"{"name":"Mace kill","world_name":"SMP","version_string":"1.21.11","total_ticks":1200}"#), ("icon.png", b"\x89PNG....")],
        );
        let files = find_files(&tmp);
        assert_eq!(files.len(), 2);
        let paths = Paths::new(tmp.join("data"));
        for (p, k) in files {
            let r = read(&p, k.clone(), "Test", None);
            let t = thumbnail(&paths, &p).expect("thumb");
            match k {
                ReplayKind::ReplayMod => {
                    assert_eq!(r.name, "Bedwars clutch");
                    assert_eq!(r.duration_secs, Some(95));
                    assert_eq!(r.world.as_deref(), Some("hypixel.net"));
                    assert!(t.starts_with("data:image/jpeg;base64,/9j/"));
                }
                ReplayKind::Flashback => {
                    assert_eq!(r.name, "Mace kill");
                    assert_eq!(r.duration_secs, Some(60));
                    assert!(t.starts_with("data:image/png"));
                }
            }
            assert!(thumbnail(&paths, &p).is_some(), "cached copy works");
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod video_tests {
    use super::*;

    #[test]
    fn finds_exported_videos() {
        let g = std::env::temp_dir().join(format!("mkz-vid-{}", uuid::Uuid::new_v4()));
        for f in ["replay_videos/2026-12-15 boss fight.mp4", "flashback/exports/clip_1.webm", "flashback/exports/sub/clip_2.mov", "replay_videos/notes.txt", "screenshots/x.mp4"] {
            let p = g.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let mut v: Vec<String> = find_videos(&g).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        v.sort();
        assert_eq!(v, vec!["2026-12-15 boss fight.mp4", "clip_1.webm", "clip_2.mov"]);
        let vid = read_video(&g.join("flashback/exports/clip_1.webm"), "Main", None);
        assert_eq!(vid.name, "clip 1");
        let _ = std::fs::remove_dir_all(g);
    }
}
