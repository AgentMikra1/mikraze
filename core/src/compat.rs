//! Mod compatibility from the mods themselves.
//!
//! Every Fabric mod ships a `fabric.mod.json` with its id, version, the ids it `provides`, and the
//! mods it `breaks` (crashes with) or `conflicts` with (may cause problems). Imported profiles are
//! full of plain jars with no Modrinth info, so this is the only reliable way to know what's really
//! in a profile before adding something to it.

use crate::paths::Paths;
use crate::profiles::{ContentKind, Profile};
use serde_json::Value;
use std::cmp::Ordering;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModMeta {
    pub id: String,
    pub version: String,
    pub name: String,
    pub provides: Vec<String>,
    /// (mod id, version requirement) pairs.
    pub breaks: Vec<(String, Vec<String>)>,
    pub conflicts: Vec<(String, Vec<String>)>,
    /// What it needs: (mod id, version requirement), including "minecraft" and "fabricloader".
    pub depends: Vec<(String, Vec<String>)>,
    /// Mods bundled inside the jar (META-INF/jars), as (id, version). Fabric API ships its modules
    /// this way, so other mods' "depends: fabric-api-base" is satisfied by Fabric API.
    pub bundled: Vec<(String, String)>,
    /// Paths of bundled jars inside this jar (from the "jars" field).
    pub jar_paths: Vec<String>,
    /// A launcher's own client mod (Dawn/Feather, Lunar, Badlion): it only runs inside that
    /// launcher, which supplies its libraries, and crashes everywhere else.
    pub launcher_only: Option<&'static str>,
}

/// Which launcher a mod belongs to, if it's one of those launcher-only client mods.
fn launcher_only(id: &str, text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    if matches!(id, "dawn" | "feather" | "feather-client" | "featherclient" | "feather_client") || t.contains("net.digitalingot") {
        return Some("Dawn (Feather)");
    }
    if id.starts_with("lunar") || t.contains("com.moonsworth") {
        return Some("Lunar Client");
    }
    if id.starts_with("badlion") || t.contains("net.badlion") {
        return Some("Badlion Client");
    }
    None
}

/// A mod that's in the profile, with the file it came from.
#[derive(Debug, Clone)]
pub struct Installed {
    pub file: String,
    pub meta: ModMeta,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The same mod (or one providing the same id) is already there.
    Duplicate(String),
    /// One of the two says it crashes with the other.
    Breaks(String),
    /// One of the two says it may cause problems with the other.
    Conflicts(String),
}

impl Problem {
    pub fn reason(&self) -> String {
        match self {
            Problem::Duplicate(f) => format!("already in this profile ({f})"),
            Problem::Breaks(m) => format!("crashes together with {m}"),
            Problem::Conflicts(m) => format!("may cause problems with {m}"),
        }
    }
}

fn requirement_list(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec!["*".into()],
    }
}

fn relation_map(v: Option<&Value>) -> Vec<(String, Vec<String>)> {
    match v {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), requirement_list(v))).collect(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| (s.to_string(), vec!["*".into()]))).collect(),
        _ => vec![],
    }
}

/// Parses a fabric.mod.json. Tolerates the comments and trailing commas some mods ship.
pub fn parse_meta(text: &str) -> Option<ModMeta> {
    let v: Value = serde_json::from_str(text).or_else(|_| serde_json::from_str(&clean_json(text))).ok()?;
    let id = v.get("id")?.as_str()?.to_string();
    Some(ModMeta {
        name: v.get("name").and_then(Value::as_str).unwrap_or(&id).to_string(),
        version: v.get("version").and_then(Value::as_str).unwrap_or("").to_string(),
        provides: v
            .get("provides")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        breaks: relation_map(v.get("breaks")),
        conflicts: relation_map(v.get("conflicts")),
        depends: relation_map(v.get("depends")),
        bundled: vec![],
        launcher_only: launcher_only(&id, text),
        jar_paths: v
            .get("jars")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|j| j.get("file").and_then(Value::as_str).map(String::from)).collect())
            .unwrap_or_default(),
        id,
    })
}

/// Strips // and /* */ comments and trailing commas (outside strings).
fn clean_json(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let (mut i, mut in_str) = (0, false);
    while i < c.len() {
        let ch = c[i];
        if in_str {
            out.push(ch);
            if ch == '\\' && i + 1 < c.len() {
                out.push(c[i + 1]);
                i += 1;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
            out.push(ch);
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        } else if ch == ',' {
            let next = c[i + 1..].iter().find(|x| !x.is_whitespace());
            if !matches!(next, Some('}') | Some(']')) {
                out.push(ch);
            }
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out
}

/// Reads fabric.mod.json from a jar, plus the ids of the mods bundled inside it.
pub fn read_jar(path: &Path) -> Option<ModMeta> {
    let z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    read_zip(z, 0)
}

fn read_zip<R: std::io::Read + std::io::Seek>(mut z: zip::ZipArchive<R>, depth: u32) -> Option<ModMeta> {
    let mut text = String::new();
    {
        let mut f = z.by_name("fabric.mod.json").ok()?;
        f.by_ref().take(512 * 1024).read_to_string(&mut text).ok()?;
    }
    let mut meta = parse_meta(text.trim_start_matches('\u{feff}'))?;
    if depth < 2 {
        for jp in meta.jar_paths.clone() {
            let mut buf = vec![];
            let Ok(f) = z.by_name(&jp) else { continue };
            if f.size() > 64 * 1024 * 1024 || f.take(64 * 1024 * 1024).read_to_end(&mut buf).is_err() {
                continue;
            }
            let Ok(inner) = zip::ZipArchive::new(std::io::Cursor::new(buf)) else { continue };
            if let Some(m) = read_zip(inner, depth + 1) {
                for id in std::iter::once(m.id.clone()).chain(m.provides.iter().cloned()) {
                    meta.bundled.push((id, m.version.clone()));
                }
                meta.bundled.extend(m.bundled);
            }
        }
    }
    Some(meta)
}

/// Every enabled mod jar in the profile's mods folder (whether Mikraze knows it or not).
pub fn scan(paths: &Paths, profile: &Profile) -> Vec<Installed> {
    let dir = paths.game_dir(&profile.id).join(ContentKind::Mod.folder());
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = vec![];
    for e in rd.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if !file.to_lowercase().ends_with(".jar") {
            continue;
        }
        if let Some(meta) = read_jar(&e.path()) {
            out.push(Installed { file, meta });
        }
    }
    out
}

// ---------- version requirements ----------

/// Splits "1.21.11-beta.2+build.5" into comparable parts: numbers and a pre-release tag.
fn version_key(v: &str) -> (Vec<u64>, Option<String>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or("");
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (v, None),
    };
    let nums = core.split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect();
    (nums, pre)
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (an, ap) = version_key(a);
    let (bn, bp) = version_key(b);
    for i in 0..an.len().max(bn.len()) {
        let x = an.get(i).copied().unwrap_or(0);
        let y = bn.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            Ordering::Equal => {}
            o => return o,
        }
    }
    match (ap, bp) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => x.cmp(&y),
    }
}

/// One Fabric version predicate like ">=0.5", "<1.8", "~1.2", "^2", "1.0.x" or "*".
fn matches_one(version: &str, pred: &str) -> bool {
    let pred = pred.trim();
    if pred.is_empty() || pred == "*" {
        return true;
    }
    // Several space-separated predicates all have to match.
    if pred.contains(' ') {
        return pred.split_whitespace().all(|p| matches_one(version, p));
    }
    let ops = [">=", "<=", ">", "<", "=", "~", "^"];
    let (op, target) = ops.iter().find(|o| pred.starts_with(**o)).map(|o| (*o, &pred[o.len()..])).unwrap_or(("", pred));
    let target = target.trim();
    if target.ends_with(".x") || target.ends_with(".X") || target.ends_with(".*") {
        let prefix = &target[..target.len() - 2];
        return version_key(version).0.starts_with(&version_key(prefix).0);
    }
    let ord = compare_versions(version, target);
    match op {
        ">=" => ord != Ordering::Less,
        "<=" => ord != Ordering::Greater,
        ">" => ord == Ordering::Greater,
        "<" => ord == Ordering::Less,
        "~" => {
            let (t, _) = version_key(target);
            let (v, _) = version_key(version);
            ord != Ordering::Less && v.first() == t.first() && v.get(1) == t.get(1)
        }
        "^" => {
            let (t, _) = version_key(target);
            ord != Ordering::Less && version_key(version).0.first() == t.first()
        }
        _ => ord == Ordering::Equal,
    }
}

/// A requirement list is "any of these".
pub fn matches(version: &str, reqs: &[String]) -> bool {
    reqs.is_empty() || reqs.iter().any(|r| matches_one(version, r))
}

fn ids(m: &ModMeta) -> impl Iterator<Item = &str> {
    std::iter::once(m.id.as_str()).chain(m.provides.iter().map(String::as_str))
}

/// Does `a` declare a relation (breaks/conflicts) against `b`?
fn declares(list: &[(String, Vec<String>)], b: &ModMeta) -> bool {
    list.iter().any(|(id, reqs)| ids(b).any(|x| x == id) && matches(&b.version, reqs))
}

/// Why a new mod can't go next to what's installed, if anything.
pub fn check(new: &ModMeta, installed: &[Installed]) -> Option<Problem> {
    let builtin = ["minecraft", "java", "fabricloader"];
    if builtin.contains(&new.id.as_str()) {
        return None;
    }
    for i in installed {
        if ids(new).any(|x| ids(&i.meta).any(|y| y == x)) {
            return Some(Problem::Duplicate(i.file.clone()));
        }
    }
    for i in installed {
        if declares(&new.breaks, &i.meta) || declares(&i.meta.breaks, new) {
            return Some(Problem::Breaks(i.meta.name.clone()));
        }
    }
    for i in installed {
        if declares(&new.conflicts, &i.meta) || declares(&i.meta.conflicts, new) {
            return Some(Problem::Conflicts(i.meta.name.clone()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(json: &str) -> ModMeta {
        parse_meta(json).unwrap()
    }
    fn inst(file: &str, json: &str) -> Installed {
        Installed { file: file.into(), meta: meta(json) }
    }

    #[test]
    fn versions_compare_like_fabric() {
        assert_eq!(compare_versions("0.8.12+mc1.21.11", "0.8.2"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0-beta.2", "1.0.0"), Ordering::Less);
        assert!(matches("1.7.9", &["<1.8".into()]));
        assert!(!matches("1.8.0", &["<1.8".into()]));
        assert!(matches("2.1", &[">=2 <3".into()]));
        assert!(matches("0.5.3", &["0.5.x".into()]));
        assert!(matches("9", &["*".into()]));
        assert!(matches("1.2.9", &["~1.2.1".into()]) && !matches("1.3.0", &["~1.2.1".into()]));
        assert!(matches("3.0.0", &["<1".into(), ">=3".into()]), "a list means any of them");
    }

    #[test]
    fn reads_messy_mod_json() {
        assert_eq!(meta("{\"id\":\"é\", // ñ\n \"name\":\"Ünï\",}").name, "Ünï");
        let m = meta("{\n // comment\n \"schemaVersion\": 1, \"id\": \"x\", \"version\": \"1.0\", /* c */ \"provides\": [\"y\",],\n \"breaks\": {\"optifabric\": \"*\", \"iris\": [\"<1.8\"]},\n}");
        assert_eq!(m.id, "x");
        assert_eq!(m.provides, vec!["y"]);
        assert_eq!(m.breaks.len(), 2);
        assert!(parse_meta("{\"name\": \"no id\"}").is_none());
    }

    #[test]
    fn finds_duplicates_and_clashes() {
        let sodium = meta(r#"{"id":"sodium","version":"0.8.12","name":"Sodium","breaks":{"optifabric":"*","iris":"<1.8"}}"#);
        // Same mod already there as a plain jar from an import.
        let inst1 = vec![inst("sodium-fabric-0.8.10.jar", r#"{"id":"sodium","version":"0.8.10","name":"Sodium"}"#)];
        assert_eq!(check(&sodium, &inst1), Some(Problem::Duplicate("sodium-fabric-0.8.10.jar".into())));
        // Embeddium provides "sodium".
        let inst2 = vec![inst("embeddium.jar", r#"{"id":"embeddium","provides":["sodium"],"version":"1","name":"Embeddium"}"#)];
        assert!(matches!(check(&sodium, &inst2), Some(Problem::Duplicate(_))));
        // New mod says it breaks an installed one.
        let inst3 = vec![inst("of.jar", r#"{"id":"optifabric","version":"1.14","name":"OptiFabric"}"#)];
        assert_eq!(check(&sodium, &inst3), Some(Problem::Breaks("OptiFabric".into())));
        // Version-limited: old Iris breaks, new Iris is fine.
        let old_iris = vec![inst("iris.jar", r#"{"id":"iris","version":"1.7.2","name":"Iris"}"#)];
        let new_iris = vec![inst("iris.jar", r#"{"id":"iris","version":"1.9.0","name":"Iris"}"#)];
        assert!(check(&sodium, &old_iris).is_some());
        assert!(check(&sodium, &new_iris).is_none());
        // Installed mod says it breaks the new one.
        let lithium = meta(r#"{"id":"lithium","version":"0.21.4","name":"Lithium"}"#);
        let inst4 = vec![inst("x.jar", r#"{"id":"radium","version":"1","name":"Radium","breaks":{"lithium":"*"}}"#)];
        assert_eq!(check(&lithium, &inst4), Some(Problem::Breaks("Radium".into())));
        // Soft conflict.
        let inst5 = vec![inst("y.jar", r#"{"id":"y","version":"1","name":"Y","conflicts":{"lithium":">=0.20"}}"#)];
        assert_eq!(check(&lithium, &inst5), Some(Problem::Conflicts("Y".into())));
        assert!(check(&lithium, &inst1).is_none());
    }

    #[test]
    fn reads_jars() {
        let dir = std::env::temp_dir().join(format!("mikraze-compat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let jar = dir.join("a.jar");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        w.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, "\u{feff}{\"id\":\"abc\",\"version\":\"2\"}".as_bytes()).unwrap();
        w.finish().unwrap();
        assert_eq!(read_jar(&jar).unwrap().id, "abc");
        assert!(read_jar(&dir.join("missing.jar")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
