//! Changing skins from the launcher.
//!
//! * The skin library: PNGs saved in `skins/` with a name and arm type, to switch between in one click.
//! * Microsoft accounts get their **real** skin and cape changed through Mojang's own skin API, so
//!   everyone sees it on every server. For Prism accounts this needs Prism's Minecraft login token:
//!   it is read from Prism's `accounts.json` only for that one request, sent only to
//!   api.minecraftservices.com, and never saved or shown anywhere.
//! * Offline accounts get a **Mikraze skin**: stored on the Mikraze server, and shown by the HUD mod
//!   to every Mikraze player (only offline UUIDs, so nobody can cover up a real player's skin).

use crate::activation;
use crate::auth::{AccountKind, AccountStore};
use crate::cosmetics;
use crate::net::Net;
use crate::paths::Paths;
use crate::prism::PrismInfo;
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::path::PathBuf;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const SERVICES: &str = "https://api.minecraftservices.com/minecraft/profile";
const MOJANG_NAME: &str = "https://api.mojang.com/users/profiles/minecraft/";
const SESSION: &str = "https://sessionserver.mojang.com/session/minecraft/profile/";

// ------------------------------------------------------------------ library

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibSkin {
    pub id: String,
    pub name: String,
    /// "classic" (wide arms) or "slim".
    pub variant: String,
    /// Short SHA-1 of the PNG, to spot duplicates and which one an account wears.
    pub hash: String,
    pub added: u64,
    #[serde(default, skip_deserializing)]
    pub data_url: String,
}

fn lib_dir(paths: &Paths) -> PathBuf {
    paths.root.join("skins")
}

fn index_file(paths: &Paths) -> PathBuf {
    lib_dir(paths).join("library.json")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn hash(png: &[u8]) -> String {
    hex::encode(Sha1::digest(png))[..16].to_string()
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", B64.encode(png))
}

fn clean_variant(v: &str) -> &'static str {
    if v.eq_ignore_ascii_case("slim") { "slim" } else { "classic" }
}

fn clean_name(n: &str) -> String {
    let n: String = n.chars().filter(|c| !c.is_control()).take(32).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "Skin".into() } else { n }
}

/// Checks the bytes are a 64×64 PNG skin (the launcher turns old 64×32 skins into 64×64 first).
pub fn check_png(b: &[u8]) -> Result<()> {
    if b.len() > 64 * 1024 || !b.starts_with(b"\x89PNG\r\n\x1a\n") || b.len() < 24 || &b[12..16] != b"IHDR" {
        bail!("That isn't a Minecraft skin (it must be a PNG file).");
    }
    let w = u32::from_be_bytes(b[16..20].try_into()?);
    let h = u32::from_be_bytes(b[20..24].try_into()?);
    if (w, h) != (64, 64) {
        bail!("A skin must be 64×64 pixels (this one is {w}×{h}).");
    }
    Ok(())
}

fn load_index(paths: &Paths) -> Vec<LibSkin> {
    std::fs::read(index_file(paths)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_index(paths: &Paths, list: &[LibSkin]) -> Result<()> {
    std::fs::create_dir_all(lib_dir(paths))?;
    std::fs::write(index_file(paths), serde_json::to_vec_pretty(list)?)?;
    Ok(())
}

fn png_of(paths: &Paths, id: &str) -> Result<Vec<u8>> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("bad skin id");
    }
    std::fs::read(lib_dir(paths).join(format!("{id}.png"))).context("That skin file is missing.")
}

/// Every saved skin, newest first, with its picture.
pub fn list(paths: &Paths) -> Vec<LibSkin> {
    let mut out: Vec<LibSkin> = load_index(paths)
        .into_iter()
        .filter_map(|mut s| {
            let b = png_of(paths, &s.id).ok()?;
            s.data_url = data_url(&b);
            Some(s)
        })
        .collect();
    out.sort_by(|a, b| b.added.cmp(&a.added));
    out
}

/// Saves a skin. The same picture twice just gives back the one already saved.
pub fn add(paths: &Paths, name: &str, png: &[u8], variant: &str) -> Result<LibSkin> {
    check_png(png)?;
    let h = hash(png);
    let mut list = load_index(paths);
    if let Some(s) = list.iter().find(|s| s.hash == h) {
        let mut s = s.clone();
        s.data_url = data_url(png);
        return Ok(s);
    }
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    std::fs::create_dir_all(lib_dir(paths))?;
    std::fs::write(lib_dir(paths).join(format!("{id}.png")), png)?;
    let s = LibSkin { id, name: clean_name(name), variant: clean_variant(variant).into(), hash: h, added: now(), data_url: String::new() };
    list.push(s.clone());
    save_index(paths, &list)?;
    Ok(LibSkin { data_url: data_url(png), ..s })
}

pub fn update(paths: &Paths, id: &str, name: Option<&str>, variant: Option<&str>) -> Result<()> {
    let mut list = load_index(paths);
    let s = list.iter_mut().find(|s| s.id == id).ok_or_else(|| anyhow!("That skin isn't in your library."))?;
    if let Some(n) = name {
        s.name = clean_name(n);
    }
    if let Some(v) = variant {
        s.variant = clean_variant(v).into();
    }
    save_index(paths, &list)
}

pub fn remove(paths: &Paths, id: &str) -> Result<()> {
    let mut list = load_index(paths);
    list.retain(|s| s.id != id);
    let _ = std::fs::remove_file(lib_dir(paths).join(format!("{id}.png")));
    save_index(paths, &list)
}

/// Any player's current skin, by name (public Mojang profile), saved into the library.
pub async fn add_from_player(net: &Net, paths: &Paths, player: &str) -> Result<LibSkin> {
    let player = player.trim();
    if player.is_empty() || player.len() > 16 || !player.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("Type a Minecraft player name.");
    }
    let r = net.client.get(format!("{MOJANG_NAME}{player}")).send().await.context("Couldn't reach Mojang")?;
    if r.status().as_u16() == 404 || r.status().as_u16() == 204 {
        bail!("No Minecraft player is called {player}.");
    }
    let id: Value = r.error_for_status()?.json().await?;
    let uuid = id["id"].as_str().ok_or_else(|| anyhow!("No Minecraft player is called {player}."))?;
    let real = id["name"].as_str().unwrap_or(player).to_string();
    let p: Value = net.get_json(&format!("{SESSION}{uuid}")).await?;
    let mut url = None;
    let mut variant = "classic";
    for prop in p["properties"].as_array().into_iter().flatten() {
        if prop["name"] == "textures" {
            let t: Value = serde_json::from_slice(&B64.decode(prop["value"].as_str().unwrap_or_default())?)?;
            url = t["textures"]["SKIN"]["url"].as_str().map(String::from);
            if t["textures"]["SKIN"]["metadata"]["model"] == "slim" {
                variant = "slim";
            }
        }
    }
    let url = url.ok_or_else(|| anyhow!("{real} uses a default skin."))?;
    let png = texture(net, &url).await?;
    if check_png(&png).is_err() {
        bail!("{real} has an old 64×32 skin; download it and add the file instead.");
    }
    add(paths, &real, &png, variant)
}

/// Downloads a Mojang texture (skins and capes live on textures.minecraft.net only).
async fn texture(net: &Net, url: &str) -> Result<Vec<u8>> {
    let url = url.replacen("http://", "https://", 1);
    if !url.starts_with("https://textures.minecraft.net/") {
        bail!("unexpected texture address");
    }
    let b = net.client.get(&url).send().await?.error_for_status()?.bytes().await?.to_vec();
    if !b.starts_with(b"\x89PNG") {
        bail!("not a png");
    }
    Ok(b)
}

// ------------------------------------------------------------------ accounts

#[derive(Debug, Clone, Serialize, Default)]
pub struct Cape {
    pub id: String,
    pub name: String,
    pub active: bool,
    /// The whole 64×32 cape texture.
    pub data_url: String,
}

/// What the skin screen shows for one account.
#[derive(Debug, Clone, Serialize, Default)]
pub struct AccountSkin {
    /// "real": a Microsoft account (Mojang skin). "mikraze": an offline account (Mikraze skin).
    pub mode: String,
    pub name: String,
    pub uuid: String,
    /// The skin worn now; empty for a default skin.
    pub data_url: String,
    pub variant: String,
    pub hash: String,
    pub capes: Vec<Cape>,
}

/// Which account a switcher key ("prism:Name" or "local:uuid") means, and how to change its skin.
enum Target {
    /// A Minecraft login token, used for this request only.
    Real { token: String },
    Mikraze,
}

struct Resolved {
    name: String,
    uuid: String,
    target: Target,
}

fn jwt_exp(token: &str) -> Option<u64> {
    let payload = token.split('.').nth(1)?;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice::<Value>(&raw).ok()?["exp"].as_u64()
}

const PRISM_STALE: &str = "Prism's login for this account has run out. Open Prism and start any instance (or click Refresh in Manage Accounts), then try again.";

/// Reads Prism's Minecraft token for one account, for a single request. Never stored.
fn prism_token(prism: &PrismInfo, name: &str) -> Result<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(prism.data_dir.join("accounts.json")).context("Couldn't read Prism's accounts")?)?;
    let acc = v["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["profile"]["name"].as_str() == Some(name))
        .ok_or_else(|| anyhow!("{name} isn't in Prism any more."))?;
    let token = acc["ygg"]["token"].as_str().filter(|t| !t.is_empty()).ok_or_else(|| anyhow!(PRISM_STALE))?;
    if let Some(exp) = jwt_exp(token) {
        if exp <= now() + 60 {
            bail!(PRISM_STALE);
        }
    }
    Ok(token.to_string())
}

fn resolve(paths: &Paths, prism: Option<&PrismInfo>, key: &str) -> Result<Resolved> {
    if let Some(name) = key.strip_prefix("prism:") {
        let p = prism.ok_or_else(|| anyhow!("Prism Launcher wasn't found."))?;
        let prof = p.profiles.iter().find(|x| x.name == name).ok_or_else(|| anyhow!("{name} isn't in Prism any more."))?;
        let target = if prof.offline { Target::Mikraze } else { Target::Real { token: prism_token(p, name)? } };
        let uuid = if prof.uuid.len() == 32 { prof.uuid.clone() } else { crate::auth::offline_uuid(name) };
        return Ok(Resolved { name: name.into(), uuid, target });
    }
    let uuid = key.strip_prefix("local:").ok_or_else(|| anyhow!("Unknown account."))?;
    let store = AccountStore::load(paths);
    let a = store.accounts.iter().find(|a| a.uuid == uuid).ok_or_else(|| anyhow!("That account was removed."))?;
    let target = match a.kind {
        AccountKind::Offline => Target::Mikraze,
        AccountKind::Microsoft => {
            if a.access_token.is_empty() || (a.expires_at > 0 && a.expires_at <= now() + 60) {
                bail!("This account's login has run out. Start the game with it once, then try again.");
            }
            Target::Real { token: a.access_token.clone() }
        }
    };
    Ok(Resolved { name: a.name.clone(), uuid: a.uuid.clone(), target })
}

async fn services(net: &Net, token: &str, req: reqwest::RequestBuilder) -> Result<Value> {
    let r = req.bearer_auth(token).timeout(std::time::Duration::from_secs(20)).send().await.context("Couldn't reach Minecraft's skin server")?;
    let status = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let _ = net;
    match status {
        200..=299 => Ok(v),
        401 => bail!("{PRISM_STALE}"),
        429 => bail!("Minecraft's skin server says slow down: wait a minute and try again."),
        400 => bail!("Minecraft didn't accept that skin: {}", v["errorMessage"].as_str().or(v["error"].as_str()).unwrap_or("bad image")),
        _ => bail!("Minecraft's skin server answered {status}."),
    }
}

async fn real_state(net: &Net, paths: &Paths, r: &Resolved, token: &str, v: Option<Value>) -> Result<AccountSkin> {
    let v = match v {
        Some(v) if v["skins"].is_array() => v,
        _ => services(net, token, net.client.get(SERVICES)).await?,
    };
    let mut out = AccountSkin { mode: "real".into(), name: v["name"].as_str().unwrap_or(&r.name).into(), uuid: r.uuid.clone(), variant: "classic".into(), ..Default::default() };
    if let Some(s) = v["skins"].as_array().into_iter().flatten().find(|s| s["state"] == "ACTIVE") {
        out.variant = clean_variant(s["variant"].as_str().unwrap_or("classic")).into();
        if let Ok(b) = texture(net, s["url"].as_str().unwrap_or_default()).await {
            out.hash = hash(&b);
            out.data_url = data_url(&b);
            // The switcher's head updates right away.
            let dir = paths.root.join("cache").join("skins");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(format!("{}.png", r.uuid)), &b);
        }
    }
    let capes_dir = paths.root.join("cache").join("capes");
    for c in v["capes"].as_array().into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or_default().to_string();
        if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
            continue;
        }
        let file = capes_dir.join(format!("{id}.png"));
        let png = match std::fs::read(&file) {
            Ok(b) => b,
            Err(_) => match texture(net, c["url"].as_str().unwrap_or_default()).await {
                Ok(b) => {
                    let _ = std::fs::create_dir_all(&capes_dir);
                    let _ = std::fs::write(&file, &b);
                    b
                }
                Err(_) => vec![],
            },
        };
        out.capes.push(Cape {
            id,
            name: c["alias"].as_str().unwrap_or("Cape").replace('_', " "),
            active: c["state"] == "ACTIVE",
            data_url: if png.is_empty() { String::new() } else { data_url(&png) },
        });
    }
    Ok(out)
}

/// The Mikraze skin of an offline account (from the Mikraze server).
async fn mikraze_state(net: &Net, r: &Resolved) -> AccountSkin {
    let mut out = AccountSkin { mode: "mikraze".into(), name: r.name.clone(), uuid: r.uuid.clone(), variant: "classic".into(), ..Default::default() };
    let base = activation::SERVER.trim_end_matches('/');
    if let Ok(resp) = net.client.get(format!("{base}/skin/{}", r.uuid)).timeout(std::time::Duration::from_secs(10)).send().await {
        if resp.status().is_success() {
            let variant = resp.headers().get("x-skin-variant").and_then(|v| v.to_str().ok()).unwrap_or("classic").to_string();
            if let Ok(b) = resp.bytes().await {
                if check_png(&b).is_ok() {
                    out.variant = clean_variant(&variant).into();
                    out.hash = hash(&b);
                    out.data_url = data_url(&b);
                }
            }
        }
    }
    out
}

/// What an account wears now.
pub async fn account(net: &Net, paths: &Paths, prism: Option<&PrismInfo>, key: &str) -> Result<AccountSkin> {
    let r = resolve(paths, prism, key)?;
    match &r.target {
        Target::Real { token } => real_state(net, paths, &r, token, None).await,
        Target::Mikraze => Ok(mikraze_state(net, &r).await),
    }
}

async fn mikraze_post(net: &Net, paths: &Paths, path: &str, body: Value) -> Result<()> {
    let token = cosmetics::token(paths, net).await.ok_or_else(|| anyhow!("Mikraze skins need an activated Mikraze (an invite code)."))?;
    let mut body = body;
    body["token"] = json!(token);
    let (status, v) = activation::post(net, activation::SERVER, path, &body, None).await?;
    if v["ok"].as_bool() != Some(true) {
        bail!("{}", v["message"].as_str().map(String::from).unwrap_or(format!("The Mikraze server said no ({status}).")));
    }
    Ok(())
}

/// Puts a library skin on an account. `variant` overrides the library's arm type.
pub async fn apply(net: &Net, paths: &Paths, prism: Option<&PrismInfo>, key: &str, skin_id: &str, variant: Option<&str>) -> Result<AccountSkin> {
    let r = resolve(paths, prism, key)?;
    let lib = load_index(paths).into_iter().find(|s| s.id == skin_id).ok_or_else(|| anyhow!("That skin isn't in your library."))?;
    let png = png_of(paths, skin_id)?;
    check_png(&png)?;
    let variant = clean_variant(variant.unwrap_or(&lib.variant));
    match &r.target {
        Target::Real { token } => {
            let form = reqwest::multipart::Form::new()
                .text("variant", variant)
                .part("file", reqwest::multipart::Part::bytes(png).file_name("skin.png").mime_str("image/png")?);
            let v = services(net, token, net.client.post(format!("{SERVICES}/skins")).multipart(form)).await?;
            real_state(net, paths, &r, token, Some(v)).await
        }
        Target::Mikraze => {
            mikraze_post(net, paths, "/skin/save", json!({ "uuid": r.uuid, "name": r.name, "variant": variant, "png": B64.encode(&png) })).await?;
            Ok(AccountSkin { mode: "mikraze".into(), name: r.name, uuid: r.uuid, data_url: data_url(&png), variant: variant.into(), hash: hash(&png), capes: vec![] })
        }
    }
}

/// Back to the default skin.
pub async fn reset(net: &Net, paths: &Paths, prism: Option<&PrismInfo>, key: &str) -> Result<AccountSkin> {
    let r = resolve(paths, prism, key)?;
    match &r.target {
        Target::Real { token } => {
            let v = services(net, token, net.client.delete(format!("{SERVICES}/skins/active"))).await?;
            let _ = std::fs::remove_file(paths.root.join("cache").join("skins").join(format!("{}.png", r.uuid)));
            real_state(net, paths, &r, token, Some(v)).await
        }
        Target::Mikraze => {
            mikraze_post(net, paths, "/skin/remove", json!({ "uuid": r.uuid })).await?;
            Ok(AccountSkin { mode: "mikraze".into(), name: r.name, uuid: r.uuid, variant: "classic".into(), ..Default::default() })
        }
    }
}

/// Shows one of the account's Minecraft capes, or none.
pub async fn set_cape(net: &Net, paths: &Paths, prism: Option<&PrismInfo>, key: &str, cape: Option<&str>) -> Result<AccountSkin> {
    let r = resolve(paths, prism, key)?;
    let Target::Real { token } = &r.target else { bail!("Offline accounts have no Minecraft capes (pick a Mikraze cape in game instead).") };
    let v = match cape {
        Some(id) => services(net, token, net.client.put(format!("{SERVICES}/capes/active")).json(&json!({ "capeId": id }))).await?,
        None => services(net, token, net.client.delete(format!("{SERVICES}/capes/active"))).await?,
    };
    real_state(net, paths, &r, token, Some(v)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn library_adds_dedupes_updates_removes() {
        let dir = std::env::temp_dir().join(format!("mkz-lib-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        assert!(add(&paths, "x", &png(64, 32), "classic").is_err());
        assert!(add(&paths, "x", b"nope", "classic").is_err());
        let a = add(&paths, "  Knight ", &png(64, 64), "SLIM").unwrap();
        assert_eq!((a.name.as_str(), a.variant.as_str()), ("Knight", "slim"));
        let again = add(&paths, "Other", &png(64, 64), "classic").unwrap();
        assert_eq!(again.id, a.id);
        update(&paths, &a.id, Some("Dark knight"), Some("classic")).unwrap();
        let l = list(&paths);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].name.as_str(), l[0].variant.as_str()), ("Dark knight", "classic"));
        assert!(l[0].data_url.starts_with("data:image/png;base64,"));
        assert!(png_of(&paths, "../x").is_err());
        remove(&paths, &a.id).unwrap();
        assert!(list(&paths).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_prism_token_only_when_fresh() {
        let dir = std::env::temp_dir().join(format!("mkz-pt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let jwt = |exp: u64| format!("h.{}.s", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json!({ "exp": exp }).to_string()));
        let write = |tok: &str| {
            std::fs::write(dir.join("accounts.json"), json!({"accounts":[{"type":"MSA","ygg":{"token":tok},"profile":{"id":"a","name":"Mikra"}}]}).to_string()).unwrap()
        };
        let info = PrismInfo { exe: dir.clone(), data_dir: dir.clone(), instances_dir: dir.clone(), accounts: vec![], default_account: None, profiles: vec![] };
        write(&jwt(now() + 3600));
        assert!(prism_token(&info, "Mikra").is_ok());
        assert!(prism_token(&info, "Someone").is_err());
        write(&jwt(now() - 10));
        assert!(prism_token(&info, "Mikra").unwrap_err().to_string().contains("run out"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
