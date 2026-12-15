//! Reads a crash and says, in plain words, what happened and what to do.
//!
//! Sources, newest first: Minecraft's crash report (crash-reports/), the Java crash file
//! (hs_err_pid*.log, for driver crashes), and the game log (Fabric writes mod problems only there).
//! Rules cover the usual causes: out of memory, missing/wrong-version mods, mixin failures,
//! duplicate mods, graphics drivers, Vulkan, shaders, damaged worlds. When nothing matches, the
//! mods named in the stack trace and the mods added since the last good session are the suspects.

use crate::compat;
use crate::paths::Paths;
use crate::profiles::{ContentKind, Profile};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Turn these mod files off.
    DisableMods { files: Vec<String> },
    SetMemory { mb: u32 },
    InstallFabricApi,
    /// Switch the profile from Vulkan to OpenGL.
    UseOpenGl,
    /// Turn shaders off (Iris).
    ShadersOff,
    /// Open the Mods tab and run the mod check (it can download the right versions).
    ModCheck,
    /// Open the graphics driver download page for this vendor.
    UpdateDrivers { vendor: String },
    OpenWorlds,
    OpenReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionItem {
    pub label: String,
    pub primary: bool,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Culprit {
    pub name: String,
    pub id: String,
    pub file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnosis {
    /// The crash file that was read (None = only the game log).
    pub file: Option<String>,
    /// When it crashed (seconds since 1970).
    pub when: u64,
    /// Short code: memory, missing_mod, wrong_version, incompatible, mixin, duplicate, fabric_api,
    /// driver, vulkan, shader, world, java, mod, new_mods, unknown.
    pub kind: String,
    pub title: String,
    pub explanation: String,
    pub culprits: Vec<Culprit>,
    pub actions: Vec<ActionItem>,
    /// The lines that matter, for "show details".
    pub key_lines: Vec<String>,
    pub exception: String,
}

/// What the rules know about the profile.
pub struct Context<'a> {
    /// (mod id, name, file) for every jar, from fabric.mod.json.
    pub mods: Vec<(String, String, String)>,
    pub ram_mb: u32,
    /// Most this PC can give, and what suits it.
    pub max_ram_mb: u32,
    pub good_ram_mb: u32,
    pub uses_vulkan: bool,
    pub has_shaders: bool,
    /// Mod files added since the last session that closed normally.
    pub new_mods: Vec<String>,
    pub gpu_vendor: Option<&'a str>,
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

macro_rules! rx {
    ($pat:expr) => {{
        static C: OnceLock<Regex> = OnceLock::new();
        re(&C, $pat)
    }};
}

/// Ids that are never "the mod to blame".
fn is_platform(id: &str) -> bool {
    matches!(id, "minecraft" | "java" | "fabricloader" | "fabric-loader" | "mixinextras" | "fabric" | "fabric-api" | "mixin")
        || id.starts_with("fabric-")
}

fn gb(mb: u32) -> String {
    let g = mb as f64 / 1024.0;
    if g.fract() == 0.0 { format!("{g:.0} GB") } else { format!("{g:.1} GB") }
}

impl Context<'_> {
    /// A culprit by id, using `name` from the log when the jar isn't found.
    fn named(&self, id: &str, name: &str) -> Culprit {
        let mut c = self.culprit(id);
        if c.file.is_none() {
            c.name = name.to_string();
        }
        c
    }

    fn culprit(&self, id_or_name: &str) -> Culprit {
        let k = id_or_name.trim().to_lowercase();
        match self.mods.iter().find(|(id, name, _)| id.to_lowercase() == k || name.to_lowercase() == k) {
            Some((id, name, file)) => Culprit { name: name.clone(), id: id.clone(), file: Some(file.clone()) },
            None => Culprit { name: id_or_name.trim().to_string(), id: k, file: None },
        }
    }
}

fn names(c: &[Culprit]) -> String {
    c.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ")
}

fn act(label: impl Into<String>, primary: bool, action: Action) -> ActionItem {
    ActionItem { label: label.into(), primary, action }
}

fn disable(culprits: &[Culprit], primary: bool) -> Option<ActionItem> {
    let files: Vec<String> = culprits.iter().filter_map(|c| c.file.clone()).collect();
    if files.is_empty() {
        return None;
    }
    let names: Vec<&str> = culprits.iter().filter(|c| c.file.is_some()).map(|c| c.name.as_str()).collect();
    Some(act(format!("Turn off {}", names.join(" + ")), primary, Action::DisableMods { files }))
}

/// The first real exception line, and the lines worth showing.
fn key_lines(text: &str) -> (String, Vec<String>) {
    let mut exception = String::new();
    let mut keys: Vec<String> = vec![];
    let push = |l: &str, keys: &mut Vec<String>| {
        let l = l.trim();
        if !l.is_empty() && keys.len() < 16 && !keys.iter().any(|k| k == l) {
            keys.push(l.chars().take(300).collect());
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if exception.is_empty() && rx!(r"^(Caused by: )?([\w$]+\.)+[\w$]*(Exception|Error)(:.*)?$").is_match(t) {
            exception = t.trim_start_matches("Caused by: ").chars().take(300).collect();
        }
        if t.starts_with("Description:")
            || t.starts_with("Caused by:")
            || t.starts_with("- Mod ")
            || t.starts_with("- Replace mod")
            || t.starts_with("- Remove mod")
            || t.starts_with("- Install ")
            || t.contains("Incompatible mods found")
            || t.contains("from mod ")
            || t.starts_with("# Problematic frame")
            || t.starts_with("# C  [")
            || t.starts_with("# j  ")
            || t.contains("OutOfMemoryError")
            || t.contains("GLFW error")
        {
            push(t, &mut keys);
        }
    }
    if !exception.is_empty() && !keys.iter().any(|k| k.contains(&exception)) {
        keys.insert(0, exception.clone());
    }
    (exception, keys)
}

/// Mod ids named in the stack trace: mixin handler names ("handler$abc000$sodium$render"),
/// "from mod x" and "x.mixins.json".
fn trace_mods(text: &str) -> Vec<(String, usize)> {
    let mut count: HashMap<String, usize> = HashMap::new();
    // Fabric names mixin methods "handler$zza000$modid$method".
    for c in rx!(r"\$[a-z]{2,4}\d{3}\$([a-z][a-z0-9_-]{1,40})\$").captures_iter(text) {
        *count.entry(c[1].to_string()).or_default() += 1;
    }
    for c in rx!(r"from mod ([a-z][a-z0-9_-]{1,40})").captures_iter(text) {
        *count.entry(c[1].to_string()).or_default() += 3;
    }
    for c in rx!(r"\b([a-z][a-z0-9_-]{1,40})(?:\.client)?\.mixins?\.json").captures_iter(text) {
        *count.entry(c[1].to_string()).or_default() += 2;
    }
    let mut v: Vec<(String, usize)> = count.into_iter().filter(|(id, _)| !is_platform(id)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// The rules. `text` is the crash report and/or the end of the game log.
pub fn analyze(text: &str, ctx: &Context) -> Diagnosis {
    let (exception, key) = key_lines(text);
    let lower = text.to_lowercase();
    let mut d = Diagnosis {
        file: None,
        when: 0,
        kind: "unknown".into(),
        title: String::new(),
        explanation: String::new(),
        culprits: vec![],
        actions: vec![],
        key_lines: key,
        exception: exception.clone(),
    };
    let set = |d: &mut Diagnosis, kind: &str, title: String, expl: String| {
        d.kind = kind.into();
        d.title = title;
        d.explanation = expl;
    };

    // 0. A launcher's own client mod (Dawn/Feather, Lunar, Badlion) copied into this profile.
    let launcher_mod = ctx.mods.iter().find(|(id, _, _)| matches!(id.as_str(), "dawn" | "feather" | "feather-client" | "featherclient"))
        .filter(|_| lower.contains("net.digitalingot") || lower.contains("provided by 'dawn'") || lower.contains("provided by 'feather"));
    let entry_crash = rx!(r"provided by '([a-z0-9_.-]+)'").captures(text).map(|c| c[1].to_string()).filter(|id| !is_platform(id));
    if lower.contains("net.digitalingot") || launcher_mod.is_some() {
        let c = launcher_mod.map(|(id, n, f)| Culprit { name: n.clone(), id: id.clone(), file: Some(f.clone()) })
            .or_else(|| entry_crash.as_deref().map(|id| ctx.culprit(id)))
            .unwrap_or(Culprit { name: "Dawn".into(), id: "dawn".into(), file: None });
        set(&mut d, "launcher_mod", format!("{} only works inside the Dawn launcher", c.name),
            "This is Dawn's own client mod (Dawn used to be called Feather). It came along when the profile was copied from Dawn, but it needs files only Dawn has, so it crashes on startup everywhere else. Turn it off: Mikraze has its own HUD (Right Shift).".into());
        d.culprits = vec![c.clone()];
        match disable(&d.culprits, true) {
            Some(a) => d.actions.push(a),
            None => d.actions.push(act("Find it in the mod check", true, Action::ModCheck)),
        }
    }
    // 1. Memory.
    else if lower.contains("could not reserve enough space") || lower.contains("insufficient memory for the java runtime") || lower.contains("native memory allocation") {
        set(&mut d, "memory", "Your PC ran out of memory".into(),
            format!("Minecraft asked for {} but Windows couldn't give it that much (other programs use the rest). Give it less, or close Chrome, Discord and other big programs.", gb(ctx.ram_mb)));
        d.actions.push(act(format!("Set memory to {}", gb(ctx.good_ram_mb)), true, Action::SetMemory { mb: ctx.good_ram_mb }));
    } else if lower.contains("outofmemoryerror") || lower.contains("java heap space") || lower.contains("gc overhead limit") {
        let more = (ctx.ram_mb + 2048).min(ctx.max_ram_mb).max(ctx.good_ram_mb);
        set(&mut d, "memory", "Minecraft ran out of memory".into(),
            format!("The game had {} and needed more (big modpacks, high render distance and shaders use a lot).", gb(ctx.ram_mb)));
        if more > ctx.ram_mb {
            d.actions.push(act(format!("Give it {}", gb(more)), true, Action::SetMemory { mb: more }));
        } else {
            d.explanation.push_str(" This PC can't spare more, so lower the render distance or remove some mods.");
        }
    }
    // 2. Fabric couldn't load the mod set (only in the game log).
    else if lower.contains("incompatible mods found") || lower.contains("incompatible mod set") || lower.contains("mod resolution") || lower.contains("formattedexception") {
        let mut missing: Vec<(Culprit, String)> = vec![];
        let mut wrong_mc: Vec<Culprit> = vec![];
        let mut clash: Vec<Culprit> = vec![];
        let mut remove: Vec<Culprit> = vec![];
        for line in text.lines() {
            let t = line.trim();
            if let Some(c) = rx!(r"Mod '(.+?)' \(([a-z0-9_.-]+)\) \S+ requires .*?of (?:mod )?'(.+?)' \(([a-z0-9_.-]+)\), which is missing").captures(t) {
                missing.push((ctx.named(&c[2], &c[1]), c[4].to_string()));
            } else if let Some(c) = rx!(r"Mod '(.+?)' \(([a-z0-9_.-]+)\) \S+ requires .*?of (?:'Minecraft' )?\(?minecraft\)").captures(t) {
                wrong_mc.push(ctx.named(&c[2], &c[1]));
            } else if let Some(c) = rx!(r"Mod '(.+?)' \(([a-z0-9_.-]+)\) \S+ (?:is incompatible with|breaks|conflicts with)").captures(t) {
                clash.push(ctx.named(&c[2], &c[1]));
            } else if let Some(c) = rx!(r"Remove mod '(.+?)' \(([a-z0-9_.-]+)\)").captures(t) {
                remove.push(ctx.named(&c[2], &c[1]));
            }
        }
        if let Some((_, dep)) = missing.iter().find(|(_, dep)| dep == "fabric-api" || dep == "fabric" || dep.starts_with("fabric-")) {
            set(&mut d, "fabric_api", "Fabric API is missing".into(),
                format!("Almost every Fabric mod needs Fabric API, and it isn't in this profile ({dep} was asked for)."));
            d.actions.push(act("Install Fabric API", true, Action::InstallFabricApi));
            d.culprits = missing.iter().map(|(c, _)| c.clone()).collect();
        } else if !missing.is_empty() {
            let deps: Vec<String> = missing.iter().map(|(_, d)| d.clone()).collect();
            d.culprits = missing.iter().map(|(c, _)| c.clone()).collect();
            let who = names(&d.culprits);
            set(&mut d, "missing_mod", format!("A mod needs {} to work", deps.join(", ")),
                format!("{who} needs {} but it isn't in this profile. The mod check can download it.", deps.join(", ")));
            d.actions.push(act("Fix with the mod check", true, Action::ModCheck));
            if let Some(a) = disable(&d.culprits, false) {
                d.actions.push(a);
            }
        } else if !wrong_mc.is_empty() {
            d.culprits = wrong_mc;
            let who = names(&d.culprits);
            set(&mut d, "wrong_version", "A mod is made for another Minecraft version".into(),
                format!("{who} doesn't support this profile's Minecraft version. The mod check can swap it for the right version, or turn it off."));
            d.actions.push(act("Get the right version", true, Action::ModCheck));
            if let Some(a) = disable(&d.culprits, false) {
                d.actions.push(a);
            }
        } else {
            d.culprits = if remove.is_empty() { clash } else { remove };
            let who = if d.culprits.is_empty() { "a mod".to_string() } else { names(&d.culprits) };
            set(&mut d, "incompatible", "Two mods don't work together".into(),
                format!("Fabric refused to start because {who} can't run with another mod in this profile."));
            if let Some(a) = disable(&d.culprits, true) {
                d.actions.push(a);
            }
            d.actions.push(act("Open the mod check", d.actions.is_empty(), Action::ModCheck));
        }
    }
    // 3. Two copies of a mod.
    else if lower.contains("duplicate mod") || lower.contains("duplicatemodsfound") {
        set(&mut d, "duplicate", "A mod is in this profile twice".into(), "Fabric won't start with two copies of the same mod. The mod check keeps the newest and turns off the other.".into());
        d.actions.push(act("Fix with the mod check", true, Action::ModCheck));
    }
    // 4. Fabric API classes missing.
    else if rx!(r"(NoClassDefFoundError|ClassNotFoundException):? net[./]fabricmc[./]fabric[./]api").is_match(text) {
        set(&mut d, "fabric_api", "Fabric API is missing".into(), "A mod tried to use Fabric API, but it isn't in this profile.".into());
        d.actions.push(act("Install Fabric API", true, Action::InstallFabricApi));
    }
    // 5. Graphics driver (Java crash file, or OpenGL not available).
    else if let Some(vendor) = driver_crash(text) {
        set(&mut d, "driver", "The graphics driver crashed".into(),
            format!("This isn't a mod bug: the {vendor} graphics driver crashed. Updating the driver usually fixes it{}.", if ctx.uses_vulkan { "; switching this profile to OpenGL also helps" } else { "" }));
        d.actions.push(act(format!("Update {vendor} drivers"), true, Action::UpdateDrivers { vendor: vendor.to_string() }));
        if ctx.uses_vulkan {
            d.actions.push(act("Switch to OpenGL", false, Action::UseOpenGl));
        }
        if ctx.has_shaders {
            d.actions.push(act("Turn shaders off", false, Action::ShadersOff));
        }
    }
    // 6. A mod's mixin couldn't be applied.
    else if lower.contains("mixin apply") || lower.contains("mixinapplyerror") || lower.contains("mixintransformererror") || lower.contains("invalidinjectionexception") || lower.contains("critical injection failure") {
        let from: Vec<Culprit> = rx!(r"from mod ([a-z][a-z0-9_-]+)")
            .captures_iter(text)
            .map(|c| c[1].to_string())
            .filter(|id| !is_platform(id))
            .fold(vec![], |mut v: Vec<String>, id| { if !v.contains(&id) { v.push(id) } v })
            .iter()
            .map(|id| ctx.culprit(id))
            .collect();
        let culprits = if from.is_empty() { trace_mods(text).into_iter().take(1).map(|(id, _)| ctx.culprit(&id)).collect() } else { from };
        d.culprits = culprits.into_iter().take(2).collect();
        let who = d.culprits.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(" / ");
        set(&mut d, "mixin", format!("{} doesn't fit this Minecraft or another mod", if who.is_empty() { "A mod".into() } else { who.clone() }),
            "The mod changes Minecraft's code, and that change didn't fit: usually a version made for another Minecraft version, or two mods changing the same thing. Updating it or turning it off fixes it.".into());
        d.actions.push(act("Update with the mod check", false, Action::ModCheck));
        if let Some(a) = disable(&d.culprits, true) {
            d.actions.insert(0, a);
        }
    }
    // 7. Shaders.
    else if ctx.has_shaders && (lower.contains("net.irisshaders") || lower.contains("shader compilation") || lower.contains("failed to compile shader") || lower.contains("shaderpack")) {
        set(&mut d, "shader", "The shader pack crashed the game".into(), "The shader pack (or Iris, which runs it) crashed. Turn shaders off, or try another pack.".into());
        d.actions.push(act("Turn shaders off", true, Action::ShadersOff));
    }
    // 8. Vulkan.
    else if ctx.uses_vulkan && (lower.contains("polydium") || lower.contains("vulkan") || lower.contains("vkcreate") || lower.contains("vk_error")) {
        set(&mut d, "vulkan", "Vulkan mode crashed".into(), "This profile renders with Vulkan (faster, but newer). Switching it to OpenGL is the safe fix.".into());
        d.actions.push(act("Switch to OpenGL", true, Action::UseOpenGl));
    }
    // 9. Damaged world.
    else if lower.contains("level.dat") || lower.contains("failed to load level") || lower.contains("exception reading") && lower.contains("region") || lower.contains("corrupted") && lower.contains("chunk") {
        set(&mut d, "world", "A world file is damaged".into(), "Minecraft couldn't read part of the world (often after a crash or a power cut). Your other worlds are fine. Copy the world folder somewhere safe before trying again; Minecraft keeps a level.dat_old backup inside it.".into());
        d.actions.push(act("Open the worlds folder", true, Action::OpenWorlds));
    }
    // 10. Java too old for a mod.
    else if lower.contains("unsupportedclassversionerror") {
        set(&mut d, "java", "A mod needs a newer Java".into(), "One mod was made for a newer Java than this Minecraft version uses. It's almost always a mod for a newer Minecraft: get the right version or turn it off.".into());
        d.actions.push(act("Fix with the mod check", true, Action::ModCheck));
    }

    // A mod failed while starting up ("... provided by 'modid'"): that mod is the one.
    if d.title.is_empty() {
        if let Some(id) = &entry_crash {
            let c = ctx.culprit(id);
            if c.file.is_some() {
                set(&mut d, "mod", format!("{} crashed while the game was starting", c.name),
                    format!("{} failed during startup, so Minecraft couldn't load. Usually it's the wrong version for this Minecraft, or it's missing something it needs. Update it with the mod check, or turn it off.", c.name));
                d.culprits = vec![c];
                if let Some(a) = disable(&d.culprits, true) {
                    d.actions.push(a);
                }
                d.actions.push(act("Update with the mod check", false, Action::ModCheck));
            }
        }
    }
    // Nothing specific: blame the mods in the stack trace, else what's new since it last worked.
    if d.title.is_empty() {
        let suspects: Vec<Culprit> = trace_mods(text).into_iter().take(2).map(|(id, _)| ctx.culprit(&id)).filter(|c| c.file.is_some()).collect();
        if !suspects.is_empty() {
            d.culprits = suspects;
            let who = d.culprits.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(" or ");
            set(&mut d, "mod", format!("{who} probably crashed the game"), format!("The crash happened inside {who}. Turn it off to check, or update it."));
            if let Some(a) = disable(&d.culprits, true) {
                d.actions.push(a);
            }
            d.actions.push(act("Look for updates", false, Action::ModCheck));
        } else if !ctx.new_mods.is_empty() {
            let names: Vec<Culprit> = ctx.new_mods.iter().map(|f| ctx.mods.iter().find(|(_, _, file)| file == f).map(|(id, n, file)| Culprit { name: n.clone(), id: id.clone(), file: Some(file.clone()) }).unwrap_or(Culprit { name: f.clone(), id: String::new(), file: Some(f.clone()) })).collect();
            d.culprits = names.clone();
            set(&mut d, "new_mods", "It crashed after you added mods".into(),
                format!("The crash doesn't name a mod, but it worked before you added {}. Turn those off to check.", names.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ")));
            d.actions.push(act(format!("Turn off the {} new mod{}", names.len(), if names.len() > 1 { "s" } else { "" }), true, Action::DisableMods { files: ctx.new_mods.clone() }));
            d.actions.push(act("Run the mod check", false, Action::ModCheck));
        } else {
            set(&mut d, "unknown", "Minecraft crashed".into(),
                "The crash doesn't point at one mod. Run the mod check first; if it still crashes, the details below show what went wrong.".into());
            d.actions.push(act("Run the mod check", true, Action::ModCheck));
        }
    }
    d.actions.push(act("Open the full crash report", false, Action::OpenReport));
    d
}

fn driver_crash(text: &str) -> Option<&'static str> {
    let l = text.to_lowercase();
    let native = l.contains("exception_access_violation") || l.contains("sigsegv") || l.contains("problematic frame");
    let dll = |names: &[&str]| names.iter().any(|n| l.contains(n));
    if native {
        if dll(&["atio6axx", "atioglxx", "amdvlk", "amdxc64", "amdxx64", "atig6pxx"]) {
            return Some("AMD");
        }
        if dll(&["nvoglv64", "nvwgf2um", "nvgpucomp", "nvlddmkm"]) {
            return Some("NVIDIA");
        }
        if dll(&["ig9icd64", "ig75icd64", "ig7icd64", "igxelpicd64", "igvk64", "igd10iumd64", "ig8icd64"]) {
            return Some("Intel");
        }
    }
    if l.contains("glfw error 65542") || l.contains("pixel format not accelerated") || l.contains("wgl: the driver does not appear to support opengl") {
        return Some("graphics");
    }
    None
}

// ---------- finding the crash ----------

fn newest(dir: &Path, pick: impl Fn(&str) -> bool, since: u64) -> Option<(PathBuf, u64)> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| pick(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let t = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            (t + 2 >= since).then(|| (e.path(), t))
        })
        .max_by_key(|(_, t)| *t)
}

fn read_capped(p: &Path, max: usize) -> String {
    let b = std::fs::read(p).unwrap_or_default();
    let s = String::from_utf8_lossy(&b).into_owned();
    if s.len() <= max {
        return s;
    }
    // Keep the start (description, exception) and the end (the last messages).
    let head: String = s.chars().take(max / 2).collect();
    let tail: String = s.chars().rev().take(max / 2).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{head}\n...\n{tail}")
}

/// Signs that the game log ends in a crash (Fabric writes mod problems only to the log).
fn log_shows_crash(log: &str) -> bool {
    let l = log.to_lowercase();
    l.contains("incompatible mods found")
        || l.contains("mod resolution")
        || l.contains("formattedexception")
        || l.contains("---- minecraft crash report ----")
        || l.contains("outofmemoryerror")
        || l.contains("game crashed")
        || l.contains("preparing crash report")
        || l.contains("could not reserve enough space")
}

/// Finds a crash since `since` (seconds) in the profile's folder.
/// `exited_badly`: the launcher saw the game end with an error code (then the log counts even
/// without obvious crash words).
pub fn find(paths: &Paths, profile: &Profile, since: u64, exited_badly: bool) -> Option<(Option<PathBuf>, u64, String)> {
    let game = paths.game_dir(&profile.id);
    let report = newest(&game.join("crash-reports"), |n| n.starts_with("crash-") && n.ends_with(".txt"), since);
    let hs = newest(&game, |n| n.starts_with("hs_err_pid") && n.ends_with(".log"), since);
    let log_path = game.join("logs").join("latest.log");
    let log = newest(&game.join("logs"), |n| n == "latest.log" || n == "launcher-output.log", since)
        .map(|(p, t)| (read_capped(&p, 400_000), t, p));
    let log_text = log.as_ref().map(|(s, _, _)| s.clone()).unwrap_or_default();
    let log_tail: String = {
        let lines: Vec<&str> = log_text.lines().collect();
        lines[lines.len().saturating_sub(500)..].join("\n")
    };
    let _ = log_path;
    // Prefer the most specific file: crash report, then the Java crash file, then the log.
    if let Some((p, t)) = report.clone().or(hs.clone()) {
        let mut text = read_capped(&p, 400_000);
        if let Some((hp, _)) = hs.filter(|(hp, _)| *hp != p) {
            text.push_str("\n");
            text.push_str(&read_capped(&hp, 200_000));
        }
        text.push_str("\n");
        text.push_str(&log_tail);
        return Some((Some(p), t, text));
    }
    if let Some((_, t, p)) = log {
        if exited_badly || log_shows_crash(&log_tail) {
            return Some((Some(p), t, log_tail));
        }
    }
    None
}

/// Builds the context for a profile on this PC.
pub fn context<'a>(paths: &Paths, profile: &Profile, specs: Option<&'a crate::pcinfo::Specs>, uses_vulkan: bool) -> Context<'a> {
    let mut mods = vec![];
    let dir = paths.game_dir(&profile.id).join(ContentKind::Mod.folder());
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let f = e.file_name().to_string_lossy().into_owned();
        if !f.to_lowercase().ends_with(".jar") {
            continue;
        }
        if let Some(m) = compat::read_jar(&e.path()) {
            mods.push((m.id.clone(), m.name.clone(), f.clone()));
            for p in &m.provides {
                mods.push((p.clone(), m.name.clone(), f.clone()));
            }
        }
    }
    let mut files: Vec<String> = mods.iter().map(|(_, _, f)| f.clone()).collect();
    files.sort();
    files.dedup();
    let new_mods: Vec<String> = if profile.last_good_mods.is_empty() {
        vec![]
    } else {
        files.iter().filter(|f| !profile.last_good_mods.contains(f)).cloned().collect()
    };
    let has_shaders = profile.content.iter().any(|c| c.kind == ContentKind::Shader && c.enabled)
        && !std::fs::read_to_string(paths.game_dir(&profile.id).join("config").join("iris.properties")).map(|s| s.contains("enableShaders=false")).unwrap_or(false);
    let (max_ram_mb, good_ram_mb) = match specs {
        Some(s) => (crate::pcinfo::max_ram_mb(s.ram_mb), crate::pcinfo::ram_for(s, files.len())),
        None => (16384, 4096),
    };
    Context {
        mods,
        ram_mb: profile.ram_mb,
        max_ram_mb,
        good_ram_mb,
        uses_vulkan,
        has_shaders,
        new_mods,
        gpu_vendor: specs.and_then(|s| s.main_gpu()).map(|g| g.vendor.as_str()),
    }
}

/// Find + analyze. None when there's no sign of a crash.
pub fn diagnose(paths: &Paths, profile: &Profile, since: u64, exited_badly: bool, specs: Option<&crate::pcinfo::Specs>, uses_vulkan: bool) -> Option<Diagnosis> {
    let (file, when, text) = find(paths, profile, since, exited_badly)?;
    let ctx = context(paths, profile, specs, uses_vulkan);
    let mut d = analyze(&text, &ctx);
    if d.kind == "driver" && d.actions.first().map(|a| matches!(&a.action, Action::UpdateDrivers { vendor } if vendor == "graphics")).unwrap_or(false) {
        if let Some(v) = ctx.gpu_vendor.filter(|v| *v != "Other") {
            d.actions[0] = act(format!("Update {v} drivers"), true, Action::UpdateDrivers { vendor: v.to_string() });
        }
    }
    d.file = file.map(|p| p.to_string_lossy().into_owned());
    d.when = when;
    Some(d)
}

/// Where the last crash of a profile is kept, so it can be shown again later.
pub fn saved_path(paths: &Paths, id: &str) -> PathBuf {
    paths.instance(id).join("last-crash.json")
}

pub fn save(paths: &Paths, id: &str, d: &Diagnosis) {
    let _ = std::fs::write(saved_path(paths, id), serde_json::to_vec_pretty(d).unwrap_or_default());
}

pub fn load(paths: &Paths, id: &str) -> Option<Diagnosis> {
    serde_json::from_slice(&std::fs::read(saved_path(paths, id)).ok()?).ok()
}

/// Turns shaders off for Iris, keeping its other settings.
pub fn shaders_off(game_dir: &Path) -> std::io::Result<()> {
    let f = game_dir.join("config").join("iris.properties");
    let old = std::fs::read_to_string(&f).unwrap_or_default();
    let mut lines: Vec<String> = old.lines().filter(|l| !l.starts_with("enableShaders=")).map(String::from).collect();
    lines.push("enableShaders=false".into());
    std::fs::create_dir_all(f.parent().unwrap())?;
    std::fs::write(f, lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context<'static> {
        Context {
            mods: vec![
                ("sodium".into(), "Sodium".into(), "sodium-0.8.12.jar".into()),
                ("waystones".into(), "Waystones".into(), "waystones-21.1.jar".into()),
                ("xaerominimap".into(), "Xaero's Minimap".into(), "Xaeros_Minimap_24.jar".into()),
                ("polydium".into(), "Polydium".into(), "polydium.jar".into()),
                ("coolmod".into(), "Cool Mod".into(), "cool.jar".into()),
            ],
            ram_mb: 4096,
            max_ram_mb: 9728,
            good_ram_mb: 5120,
            uses_vulkan: true,
            has_shaders: false,
            new_mods: vec![],
            gpu_vendor: Some("NVIDIA"),
        }
    }

    fn first(d: &Diagnosis) -> &Action {
        &d.actions[0].action
    }

    #[test]
    fn out_of_memory() {
        let d = analyze("---- Minecraft Crash Report ----\nDescription: Ticking entity\n\njava.lang.OutOfMemoryError: Java heap space\n\tat foo", &ctx());
        assert_eq!(d.kind, "memory");
        assert_eq!(first(&d), &Action::SetMemory { mb: 6144 });
        assert_eq!(d.exception, "java.lang.OutOfMemoryError: Java heap space");
        let d = analyze("Error occurred during initialization of VM\nCould not reserve enough space for 12582912KB object heap", &ctx());
        assert_eq!(first(&d), &Action::SetMemory { mb: 5120 });
    }

    #[test]
    fn fabric_mod_problems() {
        let log = "[main/ERROR]: Incompatible mods found!\nnet.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\nA potential solution has been determined:\n\t - Install balm, any version.\nUnmet dependency listing:\n\t - Mod 'Waystones' (waystones) 21.1 requires any version of 'balm' (balm), which is missing!";
        let d = analyze(log, &ctx());
        assert_eq!(d.kind, "missing_mod");
        assert_eq!(d.culprits[0].name, "Waystones");
        assert_eq!(first(&d), &Action::ModCheck);
        assert!(d.key_lines.iter().any(|l| l.contains("requires any version of 'balm'")));

        let log = "Incompatible mods found!\n - Mod 'Xaero's Minimap' (xaerominimap) 24.0 requires version 1.20.1 of 'Minecraft' (minecraft), but only the wrong version is present: 1.21.11!";
        let d = analyze(log, &ctx());
        assert_eq!(d.kind, "wrong_version");
        assert_eq!(d.culprits[0].file.as_deref(), Some("Xaeros_Minimap_24.jar"));

        let log = "Incompatible mods found!\n - Mod 'Cool Mod' (coolmod) 1.0 requires any version of 'Fabric API' (fabric-api), which is missing!";
        let d = analyze(log, &ctx());
        assert_eq!(d.kind, "fabric_api");
        assert_eq!(first(&d), &Action::InstallFabricApi);

        let log = "Incompatible mods found!\n - Mod 'Sodium' (sodium) 0.8.12 is incompatible with any version of mod 'OptiFabric' (optifabric), but a matching version is present: 1.14!\nA potential solution has been determined:\n\t - Remove mod 'OptiFabric' (optifabric).";
        let d = analyze(log, &ctx());
        assert_eq!(d.kind, "incompatible");
        assert_eq!(d.culprits[0].name, "OptiFabric");
    }

    #[test]
    fn mixin_and_trace_suspects() {
        let r = "Caused by: org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered\nCaused by: org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException: Critical injection failure: @Inject annotation on onRender could not find any targets matching 'render' in net.minecraft.class_123. [PREINJECT Applicator Phase -> coolmod.mixins.json:WorldRenderMixin from mod coolmod -> Parse]";
        let d = analyze(r, &ctx());
        assert_eq!(d.kind, "mixin");
        assert_eq!(first(&d), &Action::DisableMods { files: vec!["cool.jar".into()] });
        assert!(d.title.starts_with("Cool Mod"));

        let r = "---- Minecraft Crash Report ----\nDescription: Rendering overlay\njava.lang.NullPointerException: Cannot invoke \"x\"\n\tat net.minecraft.class_1.handler$zza000$waystones$onDraw(class_1.java:12)\n\tat net.minecraft.class_1.handler$zzb000$waystones$onTick(class_1.java:20)\n\tat net.minecraft.class_2.handler$zzc000$fabric-rendering-v1$x(class_2.java:3)";
        let d = analyze(r, &ctx());
        assert_eq!(d.kind, "mod");
        assert_eq!(d.culprits[0].name, "Waystones");
        assert_eq!(first(&d), &Action::DisableMods { files: vec!["waystones-21.1.jar".into()] });
    }

    #[test]
    fn drivers_vulkan_and_new_mods() {
        let hs = "# A fatal error has been detected by the Java Runtime Environment:\n#  EXCEPTION_ACCESS_VIOLATION (0xc0000005) at pc=0x00007ff\n# Problematic frame:\n# C  [atio6axx.dll+0x1a2b3c]";
        let d = analyze(hs, &ctx());
        assert_eq!(d.kind, "driver");
        assert_eq!(first(&d), &Action::UpdateDrivers { vendor: "AMD".into() });
        assert!(d.actions.iter().any(|a| a.action == Action::UseOpenGl));

        let d = analyze("java.lang.IllegalStateException: VK_ERROR_DEVICE_LOST in polydium", &ctx());
        assert_eq!(d.kind, "vulkan");

        let mut c = ctx();
        c.uses_vulkan = false;
        c.new_mods = vec!["cool.jar".into()];
        let d = analyze("java.lang.IllegalStateException: something odd\n\tat net.minecraft.class_9.run", &c);
        assert_eq!(d.kind, "new_mods");
        assert_eq!(first(&d), &Action::DisableMods { files: vec!["cool.jar".into()] });
        c.new_mods.clear();
        assert_eq!(analyze("java.lang.IllegalStateException: odd", &c).kind, "unknown");
    }

    #[test]
    fn dawn_client_mod_and_startup_crashes() {
        let mut c = ctx();
        c.mods.push(("dawn".into(), "Dawn".into(), "dawn-fabric-1.21.11.jar".into()));
        let r = "java.lang.RuntimeException: Could not execute entrypoint stage 'preLaunch' due to errors, provided by 'dawn' at 'net.digitalingot.feather.external.VulkanModMacGuard'!\nCaused by: java.lang.NoClassDefFoundError: feather/lib/sentry/exception/ExceptionMechanismException\n\tat org.prismlauncher.EntryPoint.main(EntryPoint.java:70)";
        let d = analyze(r, &c);
        assert_eq!(d.kind, "launcher_mod");
        assert_eq!(first(&d), &Action::DisableMods { files: vec!["dawn-fabric-1.21.11.jar".into()] });
        assert!(d.explanation.contains("Dawn"));

        let r = "java.lang.RuntimeException: Could not execute entrypoint stage 'client' due to errors, provided by 'waystones' at 'net.blay09.Waystones'!\nCaused by: java.lang.NullPointerException";
        let d = analyze(r, &ctx());
        assert_eq!(d.kind, "mod");
        assert_eq!(d.culprits[0].name, "Waystones");
    }

    #[test]
    fn finds_the_crash_file() {
        let dir = std::env::temp_dir().join(format!("mkz-crash-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        let p = Profile::new("T", "1.21.11", "0.20.1", crate::profiles::Renderer::OpenGl, 4096);
        let g = paths.game_dir(&p.id);
        std::fs::create_dir_all(g.join("logs")).unwrap();
        std::fs::write(g.join("logs/latest.log"), "[Render thread/INFO]: Stopping!\n").unwrap();
        let since = crate::now_secs();
        assert!(find(&paths, &p, since, false).is_none(), "a normal log is no crash");
        std::fs::create_dir_all(g.join("crash-reports")).unwrap();
        std::fs::write(g.join("crash-reports/crash-2026-12-15_10.00.00-client.txt"), "java.lang.OutOfMemoryError: Java heap space").unwrap();
        let d = diagnose(&paths, &p, since, false, None, false).unwrap();
        assert_eq!(d.kind, "memory");
        assert!(d.file.unwrap().contains("crash-2026"));
        shaders_off(&g).unwrap();
        assert!(std::fs::read_to_string(g.join("config/iris.properties")).unwrap().contains("enableShaders=false"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
