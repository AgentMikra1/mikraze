//! What PC is Mikraze running on, and what suits it.
//!
//! Runs on every PC Mikraze is installed on (nothing is hard-coded to one machine): reads the CPU,
//! RAM and graphics card(s), rates the PC, and recommends memory, video settings and launcher
//! effects for it. Nothing here leaves the PC.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Gpu {
    pub name: String,
    /// "NVIDIA", "AMD", "Intel" or "Other".
    pub vendor: String,
    /// A separate graphics card (not built into the CPU).
    pub discrete: bool,
    pub vram_mb: u64,
    pub vulkan_1_2: bool,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, PartialOrd)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Low,
    Medium,
    High,
    Ultra,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Low => "Low-end",
            Tier::Medium => "Mid-range",
            Tier::High => "High-end",
            Tier::Ultra => "Beast",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Specs {
    pub cpu: String,
    pub cores: usize,
    pub threads: usize,
    pub ram_mb: u64,
    pub gpus: Vec<Gpu>,
    pub os: String,
    pub tier: Tier,
    /// Why this tier, in plain words ("8 GB RAM holds it back").
    pub tier_reason: String,
}

impl Specs {
    /// The graphics card games will use: the strongest one.
    pub fn main_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().max_by_key(|g| (g.discrete, g.vram_mb))
    }
}

/// Video settings written to options.txt (Sodium uses these too).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Video {
    pub render_distance: u32,
    pub simulation_distance: u32,
    /// 0 fast, 1 fancy
    pub graphics: u8,
    /// 0 all, 1 decreased, 2 minimal
    pub particles: u8,
    /// "false", "fast", "true"
    pub clouds: &'static str,
    pub entity_distance: f32,
    pub biome_blend: u32,
    pub mipmaps: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recommend {
    /// For a new profile with only Mikraze's boosts.
    pub ram_mb: u32,
    /// The most a profile should get on this PC (Windows and other apps need the rest).
    pub max_ram_mb: u32,
    pub video: Video,
    /// "low" or "full" launcher effects.
    pub effects: &'static str,
}

// ---------- detection ----------

/// Reads this PC's hardware. Takes well under a second; call it in the background at start.
pub fn detect() -> Specs {
    use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()).with_cpu(CpuRefreshKind::nothing()),
    );
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Unknown CPU".into());
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(sys.cpus().len().max(1));
    let cores = System::physical_core_count(&sys).unwrap_or(threads).max(1);
    let ram_mb = sys.total_memory() / 1024 / 1024;
    let mut gpus = crate::vulkan::gpus();
    if gpus.is_empty() {
        gpus = registry_gpus();
    }
    let os = System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into());
    let (tier, tier_reason) = rate(ram_mb, cores, threads, &gpus);
    Specs { cpu, cores, threads, ram_mb, gpus, os, tier, tier_reason }
}

/// Without a Vulkan driver (old or basic drivers), Windows still lists the cards in the registry.
#[cfg(windows)]
fn registry_gpus() -> Vec<Gpu> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Ok(root) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(class) else { return vec![] };
    let mut out = vec![];
    for sub in root.enum_keys().flatten().filter(|k| k.chars().all(|c| c.is_ascii_digit())) {
        let Ok(k) = root.open_subkey(&sub) else { continue };
        let Ok(name) = k.get_value::<String, _>("DriverDesc") else { continue };
        if name.contains("Basic Display") || name.contains("Remote") || name.contains("Virtual") {
            continue;
        }
        let vram = k
            .get_raw_value("HardwareInformation.qwMemorySize")
            .ok()
            .and_then(|v| v.bytes.get(..8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8]))))
            .or_else(|| k.get_value::<u32, _>("HardwareInformation.MemorySize").ok().map(u64::from))
            .unwrap_or(0)
            / 1024
            / 1024;
        let vendor = vendor_from_name(&name);
        let discrete = guess_discrete(&vendor, &name);
        out.push(Gpu { name, vendor, discrete, vram_mb: vram, vulkan_1_2: false });
    }
    out
}

#[cfg(not(windows))]
fn registry_gpus() -> Vec<Gpu> {
    vec![]
}

pub fn vendor_from_id(id: u32) -> String {
    match id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        _ => "Other",
    }
    .into()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn vendor_from_name(n: &str) -> String {
    let l = n.to_lowercase();
    if l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains("gtx") {
        "NVIDIA"
    } else if l.contains("amd") || l.contains("radeon") {
        "AMD"
    } else if l.contains("intel") {
        "Intel"
    } else {
        "Other"
    }
    .into()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn guess_discrete(vendor: &str, name: &str) -> bool {
    let l = name.to_lowercase();
    match vendor {
        "NVIDIA" => true,
        "Intel" => l.contains("arc") && !l.contains("arc(tm) graphics"),
        // "AMD Radeon(TM) Graphics" / "Vega 8" are built into Ryzen CPUs.
        "AMD" => l.contains("rx") || l.contains("pro w"),
        _ => false,
    }
}

// ---------- rating ----------

/// Rates the PC from its weakest important part. Minecraft leans on the CPU and RAM a lot, and on
/// the GPU for render distance and shaders.
pub fn rate(ram_mb: u64, cores: usize, threads: usize, gpus: &[Gpu]) -> (Tier, String) {
    let ram_gb = (ram_mb as f64 / 1024.0).round() as u64;
    let ram = match ram_gb {
        0..=6 => 0,
        7..=12 => 1,
        13..=24 => 2,
        _ => 3,
    };
    let cpu = match (cores, threads) {
        (0..=2, _) => 0,
        (_, 0..=4) => 0,
        (3..=5, _) => 1,
        (6..=7, _) => 2,
        _ => 3,
    };
    let best = gpus.iter().max_by_key(|g| (g.discrete, g.vram_mb));
    let gpu = match best {
        None => 1, // unknown: don't punish
        Some(g) if !g.discrete => 0,
        Some(g) if g.vram_mb < 3000 => 1,
        Some(g) if g.vram_mb < 7000 => 2,
        Some(_) => 3,
    };
    let score = ((ram + cpu + 2 * gpu) as f64 / 4.0).floor() as i32;
    // One weak part holds everything back: never more than one step above it, and little RAM
    // caps it outright (render distance and mods live in RAM).
    let weakest = ram.min(cpu).min(gpu);
    let t = score.min(weakest + 1).min(ram + if ram == weakest { 0 } else { 1 }).clamp(0, 3);
    let tier = [Tier::Low, Tier::Medium, Tier::High, Tier::Ultra][t as usize];
    let reason = if ram == cpu && cpu == gpu {
        "Balanced PC".to_string()
    } else if ram == weakest {
        format!("{ram_gb} GB RAM sets the limit")
    } else if gpu == weakest {
        match best {
            Some(g) if !g.discrete => "Built-in graphics set the limit".to_string(),
            _ => "The graphics card sets the limit".to_string(),
        }
    } else {
        format!("{cores}-core CPU sets the limit")
    };
    (tier, reason)
}

// ---------- recommendations ----------

/// The most memory a profile should get on this PC.
pub fn max_ram_mb(total_mb: u64) -> u32 {
    let total = total_mb as f64;
    // Leave Windows, Discord, OBS etc. at least 3-4 GB (and ~40% on small PCs).
    let cap = (total * 0.6).min(total - 3072.0).max(1536.0);
    round_512(cap.min(16384.0) as u32)
}

/// Memory for a profile with `mods` mods on this PC.
pub fn ram_for(specs: &Specs, mods: usize) -> u32 {
    // Vanilla + boosts runs well in 3 GB; big modpacks need roughly 1 GB more per 40 mods.
    let want = 3072 + (mods as u32).saturating_sub(12) * 26;
    let small_pc = if specs.ram_mb <= 8192 { 2560 } else { u32::MAX };
    round_512(want.min(small_pc).min(max_ram_mb(specs.ram_mb)).max(1536))
}

fn round_512(v: u32) -> u32 {
    (v / 512) * 512
}

pub fn recommend(specs: &Specs) -> Recommend {
    let video = match specs.tier {
        Tier::Low => Video { render_distance: 6, simulation_distance: 5, graphics: 0, particles: 1, clouds: "false", entity_distance: 0.75, biome_blend: 0, mipmaps: 2 },
        Tier::Medium => Video { render_distance: 10, simulation_distance: 8, graphics: 0, particles: 0, clouds: "fast", entity_distance: 1.0, biome_blend: 1, mipmaps: 4 },
        Tier::High => Video { render_distance: 14, simulation_distance: 10, graphics: 1, particles: 0, clouds: "true", entity_distance: 1.0, biome_blend: 2, mipmaps: 4 },
        Tier::Ultra => Video { render_distance: 20, simulation_distance: 12, graphics: 1, particles: 0, clouds: "true", entity_distance: 1.25, biome_blend: 3, mipmaps: 4 },
    };
    Recommend {
        ram_mb: ram_for(specs, 12),
        max_ram_mb: max_ram_mb(specs.ram_mb),
        video,
        effects: if specs.tier == Tier::Low { "low" } else { "full" },
    }
}

/// Writes the recommended video settings into a profile's options.txt, keeping every other line
/// (keybinds, sound, FOV...). Creates the file if the game hasn't made one yet.
pub fn apply_video(options_txt: &std::path::Path, v: &Video) -> std::io::Result<()> {
    let set: Vec<(&str, String)> = vec![
        ("renderDistance", v.render_distance.to_string()),
        ("simulationDistance", v.simulation_distance.to_string()),
        ("graphicsMode", v.graphics.to_string()),
        ("particles", v.particles.to_string()),
        ("renderClouds", format!("\"{}\"", v.clouds)),
        ("entityDistanceScaling", format!("{:.2}", v.entity_distance)),
        ("biomeBlendRadius", v.biome_blend.to_string()),
        ("mipmapLevels", v.mipmaps.to_string()),
    ];
    let old = std::fs::read_to_string(options_txt).unwrap_or_default();
    let mut lines: Vec<String> = old.lines().map(String::from).collect();
    for (k, val) in set {
        let line = format!("{k}:{val}");
        match lines.iter_mut().find(|l| l.split(':').next() == Some(k)) {
            Some(l) => *l = line,
            None => lines.push(line),
        }
    }
    if let Some(dir) = options_txt.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(options_txt, lines.join("\n") + "\n")
}

/// Java memory tuning for the heap size: smaller G1 regions for small heaps.
pub fn gc_region_mb(heap_mb: u32) -> u32 {
    if heap_mb < 4096 {
        8
    } else if heap_mb < 8192 {
        16
    } else {
        32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(discrete: bool, vram: u64) -> Gpu {
        Gpu { name: "x".into(), vendor: "NVIDIA".into(), discrete, vram_mb: vram, vulkan_1_2: true }
    }

    fn specs(ram_gb: u64, cores: usize, threads: usize, gpus: Vec<Gpu>) -> Specs {
        let (tier, tier_reason) = rate(ram_gb * 1024, cores, threads, &gpus);
        Specs { cpu: "cpu".into(), cores, threads, ram_mb: ram_gb * 1024, gpus, os: "Windows 11".into(), tier, tier_reason }
    }

    #[test]
    fn rates_pcs() {
        // Laptop: 8 GB, 4 cores, Intel graphics.
        let s = specs(8, 4, 8, vec![Gpu { vendor: "Intel".into(), ..gpu(false, 128) }]);
        assert_eq!(s.tier, Tier::Low);
        assert!(s.tier_reason.contains("Built-in graphics"), "{}", s.tier_reason);
        // Gaming PC: 16 GB, 6 cores, 8 GB card.
        assert_eq!(specs(16, 6, 12, vec![gpu(true, 8192)]).tier, Tier::High);
        // Beast: 32 GB, 8 cores, 12 GB card.
        assert_eq!(specs(32, 8, 16, vec![gpu(true, 12288)]).tier, Tier::Ultra);
        // Great GPU but 8 GB RAM: held back.
        let s = specs(8, 8, 16, vec![gpu(true, 12288)]);
        assert_eq!(s.tier, Tier::Medium);
        assert!(s.tier_reason.contains("8 GB RAM"));
        // Unknown GPU doesn't crash anything.
        assert_eq!(specs(16, 6, 12, vec![]).tier, Tier::Medium);
    }

    #[test]
    fn memory_fits_the_pc() {
        assert_eq!(max_ram_mb(16 * 1024), 9728);
        assert_eq!(max_ram_mb(8 * 1024), 4608);
        assert_eq!(max_ram_mb(4 * 1024), 1536);
        assert_eq!(max_ram_mb(64 * 1024), 16384);
        let s16 = specs(16, 6, 12, vec![gpu(true, 8192)]);
        assert_eq!(ram_for(&s16, 0), 3072);
        assert_eq!(ram_for(&s16, 54), 4096);
        assert_eq!(ram_for(&s16, 300), 9728, "big pack capped at what the PC can spare");
        let s8 = specs(8, 4, 8, vec![]);
        assert_eq!(ram_for(&s8, 54), 2560, "8 GB PCs stay small so Windows doesn't swap");
    }

    #[test]
    fn writes_video_settings_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("mkz-opt-{}", std::process::id()));
        let f = dir.join("options.txt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&f, "fov:0.5\nrenderDistance:32\nkey_key.jump:key.keyboard.space\n").unwrap();
        let v = recommend(&specs(8, 4, 8, vec![Gpu { vendor: "Intel".into(), ..gpu(false, 0) }])).video;
        apply_video(&f, &v).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.contains("fov:0.5") && t.contains("key_key.jump:key.keyboard.space"));
        assert!(t.contains("renderDistance:6") && !t.contains("renderDistance:32"));
        assert!(t.contains("renderClouds:\"false\""));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn detect_runs_here() {
        let s = detect();
        assert!(s.ram_mb > 0 && s.threads > 0);
    }
}
