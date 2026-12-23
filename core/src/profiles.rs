//! Profiles: each one is its own Minecraft folder with its own version, mods, packs and settings.

use crate::paths::{ensure_parent, Paths};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Renderer {
    /// Vulkan when the GPU supports it, otherwise OpenGL.
    Auto,
    Vulkan,
    OpenGl,
}

impl Renderer {
    pub fn uses_vulkan(self, gpu_supports_vulkan: bool) -> bool {
        match self {
            Renderer::Auto => gpu_supports_vulkan,
            Renderer::Vulkan => true,
            Renderer::OpenGl => false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentKind {
    Mod,
    ResourcePack,
    /// Shader pack (loaded by the Iris mod).
    Shader,
}

impl ContentKind {
    pub fn folder(self) -> &'static str {
        match self {
            ContentKind::Mod => "mods",
            ContentKind::ResourcePack => "resourcepacks",
            ContentKind::Shader => "shaderpacks",
        }
    }
    pub fn project_type(self) -> &'static str {
        match self {
            ContentKind::Mod => "mod",
            ContentKind::ResourcePack => "resourcepack",
            ContentKind::Shader => "shader",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentEntry {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version_number: String,
    pub file_name: String,
    pub kind: ContentKind,
    pub enabled: bool,
    /// Added automatically as part of the performance set.
    #[serde(default)]
    pub auto: bool,
    /// Pulled in because another mod needs it.
    #[serde(default)]
    pub dependency: bool,
    /// Projects this file says it can't run with.
    #[serde(default)]
    pub incompatible: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader_version: String,
    pub renderer: Renderer,
    pub ram_mb: u32,
    pub created: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub content: Vec<ContentEntry>,
    /// Server to join straight away when the game starts (e.g. "play.example.net").
    #[serde(default)]
    pub join_server: String,
    /// The user removed the Mikraze HUD mod from this profile, so don't add it back.
    #[serde(default)]
    pub hud_opt_out: bool,
    /// You removed Fabric API on purpose: don't add it back.
    #[serde(default)]
    pub fabric_api_opt_out: bool,
    /// Mod files of the last session that ended normally (to spot mods added since).
    #[serde(default)]
    pub last_good_mods: Vec<String>,
    /// Seconds played when the game was started directly by Mikraze (Prism keeps its own count).
    #[serde(default)]
    pub play_seconds: u64,
    /// Set when Mikraze moved this profile to OpenGL because of shader packs (Iris only works on
    /// OpenGL): the renderer it had before, to go back to once no shaders are on.
    #[serde(default)]
    pub renderer_before_shaders: Option<Renderer>,
}

/// What shader_renderer changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderSwitch {
    ToOpenGl,
    Back,
}

impl Profile {
    pub fn new(name: &str, mc_version: &str, loader_version: &str, renderer: Renderer, ram_mb: u32) -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            name: name.trim().to_string(),
            mc_version: mc_version.to_string(),
            loader_version: loader_version.to_string(),
            renderer,
            renderer_before_shaders: None,
            ram_mb,
            created: crate::now_secs(),
            last_played: None,
            content: vec![],
            join_server: String::new(),
            hud_opt_out: false,
            fabric_api_opt_out: false,
            last_good_mods: vec![],
            play_seconds: 0,
        }
    }

    pub fn has_project(&self, project_id: &str) -> bool {
        self.content.iter().any(|c| c.project_id == project_id)
    }

    /// Where a content file lives on disk (with ".disabled" when it's turned off).
    pub fn content_path(&self, paths: &Paths, entry: &ContentEntry) -> PathBuf {
        let mut name = entry.file_name.clone();
        if !entry.enabled {
            name.push_str(".disabled");
        }
        paths.game_dir(&self.id).join(entry.kind.folder()).join(name)
    }
}

fn profile_file(paths: &Paths, id: &str) -> PathBuf {
    paths.instance(id).join("profile.json")
}

pub fn save(paths: &Paths, p: &Profile) -> Result<()> {
    let f = profile_file(paths, &p.id);
    ensure_parent(&f)?;
    for sub in ["mods", "resourcepacks"] {
        std::fs::create_dir_all(paths.game_dir(&p.id).join(sub))?;
    }
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(p)?)?;
    std::fs::rename(tmp, f)?;
    Ok(())
}

pub fn load(paths: &Paths, id: &str) -> Result<Profile> {
    let f = profile_file(paths, id);
    let bytes = std::fs::read(&f).with_context(|| format!("profile {id} not found"))?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn list(paths: &Paths) -> Vec<Profile> {
    let mut out: Vec<Profile> = std::fs::read_dir(paths.instances())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| load(paths, &e.file_name().to_string_lossy()).ok())
        .collect();
    out.sort_by(|a, b| b.last_played.unwrap_or(b.created).cmp(&a.last_played.unwrap_or(a.created)));
    out
}

pub fn delete(paths: &Paths, id: &str) -> Result<()> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err(anyhow!("bad profile id"));
    }
    std::fs::remove_dir_all(paths.instance(id))?;
    Ok(())
}

/// Turns a mod or pack on/off by renaming its file to/from ".disabled".
/// Shader packs need OpenGL: moves a profile with shaders on to OpenGL, and back to the renderer
/// it had once no shader is on (unless you picked a renderer yourself since). Doesn't save.
pub fn shader_renderer(p: &mut Profile, gpu_vulkan: bool) -> Option<ShaderSwitch> {
    let shaders = p.content.iter().any(|c| c.kind == ContentKind::Shader && c.enabled);
    if shaders && p.renderer.uses_vulkan(gpu_vulkan) {
        p.renderer_before_shaders = Some(p.renderer);
        p.renderer = Renderer::OpenGl;
        return Some(ShaderSwitch::ToOpenGl);
    }
    if !shaders && p.renderer == Renderer::OpenGl {
        if let Some(before) = p.renderer_before_shaders.take() {
            p.renderer = before;
            return Some(ShaderSwitch::Back);
        }
    }
    None
}

pub fn set_enabled(paths: &Paths, p: &mut Profile, project_id: &str, enabled: bool) -> Result<()> {
    let idx = p
        .content
        .iter()
        .position(|c| c.project_id == project_id)
        .ok_or_else(|| anyhow!("not installed"))?;
    if p.content[idx].enabled == enabled {
        return Ok(());
    }
    let from = p.content_path(paths, &p.content[idx]);
    p.content[idx].enabled = enabled;
    let to = p.content_path(paths, &p.content[idx]);
    if from.exists() {
        std::fs::rename(from, to)?;
    }
    save(paths, p)
}

pub fn remove_content(paths: &Paths, p: &mut Profile, project_id: &str) -> Result<()> {
    if project_id == crate::hud::PROJECT_ID {
        p.hud_opt_out = true;
    }
    if project_id == crate::perf::FABRIC_API_ID || p.content.iter().any(|c| c.project_id == project_id && c.slug == "fabric-api") {
        p.fabric_api_opt_out = true;
    }
    if let Some(idx) = p.content.iter().position(|c| c.project_id == project_id) {
        let path = p.content_path(paths, &p.content[idx]);
        let _ = std::fs::remove_file(path);
        p.content.remove(idx);
        save(paths, p)?;
    }
    Ok(())
}

#[cfg(test)]
mod shader_switch_tests {
    use super::*;

    fn shader(on: bool) -> ContentEntry {
        let mut c: ContentEntry = serde_json::from_value(serde_json::json!({"project_id":"bsl","slug":"bsl","title":"BSL","kind":"shader","file_name":"bsl.zip","version_id":"v","version_number":"1","enabled":on})).unwrap();
        c.enabled = on;
        c
    }

    #[test]
    fn shaders_move_to_opengl_and_back() {
        let mut p = Profile::new("x", "1.21.11", "0.17", Renderer::Auto, 4096);
        assert_eq!(shader_renderer(&mut p, true), None);
        p.content.push(shader(true));
        assert_eq!(shader_renderer(&mut p, true), Some(ShaderSwitch::ToOpenGl));
        assert_eq!(p.renderer, Renderer::OpenGl);
        assert_eq!(shader_renderer(&mut p, true), None);
        p.content[0].enabled = false;
        assert_eq!(shader_renderer(&mut p, true), Some(ShaderSwitch::Back));
        assert_eq!(p.renderer, Renderer::Auto);
        // A PC without Vulkan is on OpenGL anyway: nothing to do.
        p.content[0].enabled = true;
        assert_eq!(shader_renderer(&mut p, false), None);
        // You chose OpenGL yourself: removing shaders keeps it.
        let mut q = Profile::new("y", "1.21.11", "0.17", Renderer::OpenGl, 4096);
        q.content.push(shader(false));
        assert_eq!(shader_renderer(&mut q, true), None);
        assert_eq!(q.renderer, Renderer::OpenGl);
    }
}
