//! Mikraze cosmetics: the HUD mod draws capes, hats, wings, emotes... on Mikraze players.
//!
//! What everyone wears lives on the Mikraze server (see server/worker.js). Reading it is open;
//! changing your own needs a cosmetics token, which the launcher gets with this PC's code (or
//! the owner's key) and writes into the game folder as config/mikraze-account.json.

use crate::activation;
use crate::net::Net;
use crate::paths::Paths;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// Get a new token after this long, so a revoked code stops working.
const REFRESH_SECS: u64 = 20 * 24 * 3600;

#[derive(Serialize, Deserialize, Default)]
struct Cached {
    server: String,
    token: String,
    /// Unix seconds.
    got: u64,
    /// The code (or "owner") the token was made for.
    who: String,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn cache_file(paths: &Paths) -> std::path::PathBuf {
    paths.root.join("cosmetics.json")
}

/// A cosmetics token for this PC, cached for a few weeks. None without a code or owner key.
pub async fn token(paths: &Paths, net: &Net) -> Option<String> {
    token_at(paths, net, activation::SERVER, activation::owner_key()).await
}

async fn token_at(paths: &Paths, net: &Net, server: &str, owner: Option<ed25519_dalek::SigningKey>) -> Option<String> {
    let code = activation::saved_code(paths);
    let who = if owner.is_some() { "owner".to_string() } else { code.clone()? };
    let cached: Option<Cached> = std::fs::read(cache_file(paths)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(c) = &cached {
        if c.server == server && c.who == who && now().saturating_sub(c.got) < REFRESH_SECS && !c.token.is_empty() {
            return Some(c.token.clone());
        }
    }
    let body = match &owner {
        Some(_) => json!({}),
        None => json!({ "code": code?, "device": activation::device_id() }),
    };
    match activation::post(net, server, "/cos/token", &body, owner.as_ref()).await {
        Ok((_, v)) if v.get("ok").and_then(Value::as_bool) == Some(true) => {
            let token = v.get("token").and_then(Value::as_str)?.to_string();
            let c = Cached { server: server.into(), token: token.clone(), got: now(), who };
            let _ = std::fs::write(cache_file(paths), serde_json::to_vec_pretty(&c).unwrap_or_default());
            Some(token)
        }
        // Said no (revoked code...): forget the old token too.
        Ok(_) => {
            let _ = std::fs::remove_file(cache_file(paths));
            None
        }
        // Offline: keep using the last one.
        Err(_) => cached.filter(|c| c.who == who).map(|c| c.token),
    }
}

/// Tells the game where the cosmetics server is and, when we have one, the token.
pub fn write_account(game_dir: &Path, server: &str, token: Option<&str>) -> std::io::Result<()> {
    let dir = game_dir.join("config");
    std::fs::create_dir_all(&dir)?;
    let mut v = json!({ "server": server });
    if let Some(t) = token {
        v["token"] = json!(t);
    }
    std::fs::write(dir.join("mikraze-account.json"), serde_json::to_vec_pretty(&v)?)
}

/// Before a launch: make sure the profile's game folder has the cosmetics login. Never slows a
/// launch down by more than a few seconds.
pub async fn prepare(paths: &Paths, net: &Net, profile_id: &str) {
    let token = tokio::time::timeout(std::time::Duration::from_secs(6), token(paths, net)).await.ok().flatten();
    let _ = write_account(&paths.game_dir(profile_id), activation::SERVER, token.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs against `wrangler dev` when MIKRAZE_TEST_COS is set (see server/worker.js).
    #[tokio::test]
    async fn gets_and_caches_token_from_dev_server() {
        let Ok(base) = std::env::var("MIKRAZE_TEST_COS") else { return };
        let code = std::env::var("MIKRAZE_TEST_COS_CODE").unwrap();
        let root = std::env::temp_dir().join(format!("mkz-cos-tok-{}", std::process::id()));
        let paths = Paths::new(root.clone());
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("activation.json"), serde_json::to_vec(&json!({"code": code, "last_ok": now()})).unwrap()).unwrap();
        let net = Net::new().unwrap();
        let t1 = token_at(&paths, &net, &base, None).await.expect("token");
        let t2 = token_at(&paths, &net, &base, None).await.expect("cached");
        assert_eq!(t1, t2, "second call uses the cache");
        assert_eq!(t1.len(), 48);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn writes_account_file() {
        let dir = std::env::temp_dir().join(format!("mkz-cos-{}", std::process::id()));
        write_account(&dir, "https://example.test", Some("abc")).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(dir.join("config/mikraze-account.json")).unwrap()).unwrap();
        assert_eq!(v["server"], "https://example.test");
        assert_eq!(v["token"], "abc");
        write_account(&dir, "https://example.test", None).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(dir.join("config/mikraze-account.json")).unwrap()).unwrap();
        assert!(v.get("token").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
