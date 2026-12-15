//! Invite-only activation with codes the owner can revoke.
//!
//! The owner makes a code (like MKZ-7F3K-QX92-HB4D) in the Testers panel. The code server
//! (a small Cloudflare Worker, see server/worker.js) locks a code to the first PC that redeems
//! it, so passing it on does nothing. Each launch the launcher asks the server whether its code
//! is still on; a revoked code locks the launcher again. Without internet it keeps working for
//! a few days after the last successful check.
//!
//! Each PC has a Device ID (a hash of the machine's own ID, so nothing personal is sent).
//! Owner actions (make, list, revoke...) are signed with the owner's private key, which only
//! exists on the owner's PC; the server and the launcher only know the public key.

use crate::paths::{ensure_parent, Paths};
use anyhow::{anyhow, bail, Context, Result};
use crate::net::Net;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Public key (64 hex chars) baked in by the release build. Unset = activation is off (dev builds).
pub const BUILT_IN_PUBKEY: Option<&str> = option_env!("MIKRAZE_ACTIVATION_PUBKEY");

/// The code server. Release builds can point elsewhere with MIKRAZE_CODE_SERVER.
pub const SERVER: &str = match option_env!("MIKRAZE_CODE_SERVER") {
    Some(s) => s,
    None => "https://mikraze-codes.agentmikra2000.workers.dev",
};

/// How long the launcher keeps working without reaching the server.
pub const OFFLINE_GRACE_SECS: u64 = 5 * 24 * 3600;

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// This build is invite-only.
    pub required: bool,
    pub activated: bool,
    pub owner: bool,
    pub name: Option<String>,
    pub device_id: String,
    /// This PC's code (testers only).
    pub code: Option<String>,
    /// The last check couldn't reach the server; running on the offline grace period.
    pub offline: bool,
    /// Days of offline use left (when offline).
    pub offline_days_left: Option<u32>,
    /// Why the launcher is locked, when the server said no.
    pub message: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    code: String,
    #[serde(default)]
    name: String,
    /// Unix seconds of the last time the server said yes.
    #[serde(default)]
    last_ok: u64,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn pubkey() -> Option<VerifyingKey> {
    let hex_key = BUILT_IN_PUBKEY?.trim();
    let bytes: [u8; 32] = hex::decode(hex_key).ok()?.try_into().ok()?;
    VerifyingKey::from_bytes(&bytes).ok()
}

// ---------- device id ----------

fn machine_id() -> String {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
        if let Ok(k) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(r"SOFTWARE\Microsoft\Cryptography", KEY_READ | KEY_WOW64_64KEY)
        {
            if let Ok(v) = k.get_value::<String, _>("MachineGuid") {
                return v;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for p in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
            if let Ok(v) = std::fs::read_to_string(p) {
                if !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = s.lines().find(|l| l.contains("IOPlatformUUID")) {
                return line.to_string();
            }
        }
    }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "unknown".into())
}

const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"; // Crockford base32: no I, L, O, U

fn base32(bytes: &[u8], chars: usize) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u64, 0u32);
    for b in bytes {
        buf = (buf << 8) | *b as u64;
        bits += 8;
        while bits >= 5 && out.len() < chars {
            bits -= 5;
            out.push(ALPHABET[((buf >> bits) & 31) as usize] as char);
        }
    }
    out
}

/// Format XXXX-XXXX-XXXX-XXXX. Derived from the machine ID, so it never changes for a PC.
pub fn device_id() -> String {
    device_id_from(&machine_id())
}

fn device_id_from(machine: &str) -> String {
    let h = Sha256::digest(format!("mikraze-device:{}", machine.trim().to_lowercase()).as_bytes());
    let s = base32(&h, 16);
    format!("{}-{}-{}-{}", &s[0..4], &s[4..8], &s[8..12], &s[12..16])
}

/// Accepts IDs typed loosely (lower case, spaces, O for 0, etc.).
pub fn normalize_device_id(input: &str) -> Result<String> {
    let clean: String = input
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    if clean.len() != 16 || !clean.bytes().all(|b| ALPHABET.contains(&b)) {
        bail!("That doesn't look like a Device ID (it has 16 letters/numbers, like 7K3M-Q9TX-2B8R-H4WD).");
    }
    Ok(format!("{}-{}-{}-{}", &clean[0..4], &clean[4..8], &clean[8..12], &clean[12..16]))
}

// ---------- codes ----------

/// Accepts codes typed loosely: lower case, spaces, missing dashes, O for 0.
pub fn normalize_code(input: &str) -> Result<String> {
    let mut clean: String = input
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    if let Some(rest) = clean.strip_prefix("MKZ") {
        clean = rest.to_string();
    }
    if clean.len() != 12 || !clean.bytes().all(|b| ALPHABET.contains(&b)) {
        bail!("That isn't a Mikraze code. It looks like MKZ-7F3K-QX92-HB4D.");
    }
    Ok(format!("MKZ-{}-{}-{}", &clean[0..4], &clean[4..8], &clean[8..12]))
}

#[derive(Debug, Deserialize, Default)]
struct Reply {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    name: String,
}

/// What the server said, or `Err` when it couldn't be reached.
pub(crate) async fn post(net: &Net, base: &str, path: &str, body: &Value, owner: Option<&SigningKey>) -> Result<(u16, Value)> {
    let raw = serde_json::to_string(body)?;
    let mut req = net
        .client
        .post(format!("{}{path}", base.trim_end_matches('/')))
        .header("content-type", "application/json")
        .timeout(std::time::Duration::from_secs(15));
    if let Some(key) = owner {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis().to_string();
        let sig = key.sign(format!("{ts}\n{path}\n{raw}").as_bytes());
        req = req.header("x-mikraze-ts", ts).header("x-mikraze-sig", B64.encode(sig.to_bytes()));
    }
    let resp = req.body(raw).send().await.context("Couldn't reach the Mikraze server")?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    Ok((status, v))
}

/// Server answers that mean "this code is not usable here any more".
fn is_rejection(reason: &str) -> bool {
    matches!(reason, "revoked" | "unknown" | "other_pc" | "not_activated" | "bad_request")
}

// ---------- owner key (only on the owner's PC) ----------

pub fn owner_key_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mikraze-keys").join("activation.key"))
}

/// The owner's signing key, if this PC has it and it matches this build.
pub(crate) fn owner_key() -> Option<SigningKey> {
    let txt = std::fs::read_to_string(owner_key_file()?).ok()?;
    let seed: [u8; 32] = hex::decode(txt.trim()).ok()?.try_into().ok()?;
    let key = SigningKey::from_bytes(&seed);
    match pubkey() {
        Some(p) if key.verifying_key() == p => Some(key),
        _ => None,
    }
}

const ADMIN_ACTIONS: &[&str] = &["ping", "list", "create", "revoke", "restore", "reset", "delete"];

/// Owner-only: talks to the code server's admin side (list, create, revoke, ...).
pub async fn admin(net: &Net, action: &str, body: Value) -> Result<Value> {
    let key = owner_key().ok_or_else(|| anyhow!("Only the owner's PC can manage codes."))?;
    admin_at(net, SERVER, &key, action, body).await
}

async fn admin_at(net: &Net, base: &str, key: &SigningKey, action: &str, body: Value) -> Result<Value> {
    if !ADMIN_ACTIONS.contains(&action) {
        bail!("Unknown action.");
    }
    let (status, v) = post(net, base, &format!("/admin/{action}"), &body, Some(key)).await?;
    if v.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(v);
    }
    let msg = v.get("message").and_then(Value::as_str).unwrap_or("The code server said no.");
    bail!("{msg} (HTTP {status})")
}

// ---------- this launcher ----------

fn saved_file(paths: &Paths) -> PathBuf {
    paths.root.join("activation.json")
}

/// This PC's activated code, if any (testers).
pub(crate) fn saved_code(paths: &Paths) -> Option<String> {
    load_saved(paths).map(|s| s.code).filter(|c| !c.is_empty())
}

fn load_saved(paths: &Paths) -> Option<Saved> {
    let s: Saved = serde_json::from_slice(&std::fs::read(saved_file(paths)).ok()?).ok()?;
    // Codes from 0.6.0 (MKZ.<data>.<signature>) aren't server codes.
    normalize_code(&s.code).ok().map(|code| Saved { code, ..s })
}

fn store(paths: &Paths, s: &Saved) -> Result<()> {
    let f = saved_file(paths);
    ensure_parent(&f)?;
    std::fs::write(&f, serde_json::to_vec_pretty(s)?).context("saving activation")
}

fn forget(paths: &Paths) {
    let _ = std::fs::remove_file(saved_file(paths));
}

fn base_status(device_id: String) -> Status {
    Status { required: true, activated: false, owner: false, name: None, device_id, code: None, offline: false, offline_days_left: None, message: None }
}

/// Quick, offline answer (used at startup and before actions): owner, or a saved code that
/// the server confirmed recently enough.
pub fn status(paths: &Paths) -> Status {
    let device_id = device_id();
    if pubkey().is_none() {
        return Status { required: false, activated: true, ..base_status(device_id) };
    }
    if owner_key().is_some() {
        return Status { activated: true, owner: true, name: Some("Owner".into()), ..base_status(device_id) };
    }
    local_status(paths, device_id)
}

fn local_status(paths: &Paths, device_id: String) -> Status {
    let mut st = base_status(device_id);
    if let Some(s) = load_saved(paths) {
        let age = now().saturating_sub(s.last_ok);
        st.activated = age < OFFLINE_GRACE_SECS;
        st.name = Some(s.name).filter(|n| !n.is_empty());
        st.code = Some(s.code);
        if !st.activated {
            st.message = Some("Mikraze couldn't reach its server for a few days. Connect to the internet to keep using it.".into());
        }
    }
    st
}

/// Asks the server whether this PC's code is still on. Revoked codes lock the launcher;
/// no internet keeps it running on the grace period.
pub async fn check(paths: &Paths, net: &Net) -> Status {
    let st = status(paths);
    if !st.required || st.owner {
        return st;
    }
    check_at(paths, net, SERVER, st.device_id).await
}

async fn check_at(paths: &Paths, net: &Net, base: &str, device_id: String) -> Status {
    let Some(mut saved) = load_saved(paths) else { return local_status(paths, device_id) };
    let body = json!({ "code": saved.code, "device": device_id, "version": env!("CARGO_PKG_VERSION") });
    match post(net, base, "/check", &body, None).await {
        Ok((_, v)) => {
            let r: Reply = serde_json::from_value(v).unwrap_or_default();
            if r.ok {
                saved.last_ok = now();
                if !r.name.is_empty() {
                    saved.name = r.name;
                }
                let _ = store(paths, &saved);
                local_status(paths, device_id)
            } else if is_rejection(&r.reason) {
                forget(paths);
                Status { message: Some(r.message).filter(|m| !m.is_empty()), ..local_status(paths, device_id) }
            } else {
                offline_status(paths, device_id)
            }
        }
        Err(_) => offline_status(paths, device_id),
    }
}

fn offline_status(paths: &Paths, device_id: String) -> Status {
    let mut st = local_status(paths, device_id);
    if let Some(s) = load_saved(paths) {
        st.offline = true;
        let left = OFFLINE_GRACE_SECS.saturating_sub(now().saturating_sub(s.last_ok));
        st.offline_days_left = Some(left.div_ceil(24 * 3600) as u32);
    }
    st
}

/// Redeems a code for this PC.
pub async fn activate(paths: &Paths, net: &Net, code: &str) -> Result<Status> {
    if pubkey().is_none() {
        bail!("This build doesn't need activation.");
    }
    activate_at(paths, net, SERVER, code, device_id()).await
}

async fn activate_at(paths: &Paths, net: &Net, base: &str, code: &str, device_id: String) -> Result<Status> {
    let code = normalize_code(code)?;
    let body = json!({ "code": code, "device": device_id, "version": env!("CARGO_PKG_VERSION") });
    let (_, v) = post(net, base, "/activate", &body, None)
        .await
        .map_err(|_| anyhow!("Couldn't reach the Mikraze server. Check your internet and try again."))?;
    let r: Reply = serde_json::from_value(v).unwrap_or_default();
    if !r.ok {
        bail!("{}", if r.message.is_empty() { "The code server said no.".to_string() } else { r.message });
    }
    store(paths, &Saved { code, name: r.name, last_ok: now() })?;
    Ok(local_status(paths, device_id))
}

/// Refuses an action when this launcher isn't activated.
pub fn require(paths: &Paths) -> Result<()> {
    if status(paths).activated {
        Ok(())
    } else {
        bail!("Mikraze isn't activated on this PC.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_are_stable_and_readable() {
        let a = device_id_from("4c4c4544-0042-3510-8051-b4c04f4e4b33");
        assert_eq!(a, device_id_from("4C4C4544-0042-3510-8051-B4C04F4E4B33"));
        assert_ne!(a, device_id_from("another-pc"));
        assert_eq!(a.len(), 19);
        assert_eq!(normalize_device_id(&a.to_lowercase().replace('-', " ")).unwrap(), a);
        assert!(normalize_device_id("hello").is_err());
    }

    #[test]
    fn codes_are_read_loosely() {
        assert_eq!(normalize_code("mkz-7f3k-qx92-hb4d").unwrap(), "MKZ-7F3K-QX92-HB4D");
        assert_eq!(normalize_code(" 7F3K QX92 HB4D ").unwrap(), "MKZ-7F3K-QX92-HB4D");
        assert_eq!(normalize_code("MKZ-7F3K-QX92-HBOD").unwrap(), "MKZ-7F3K-QX92-HB0D");
        assert!(normalize_code("MKZ.eyJu.abc").is_err());
        assert!(normalize_code("hello").is_err());
    }

    #[test]
    fn grace_period_and_old_codes() {
        let tmp = std::env::temp_dir().join(format!("mikraze-grace-{}", std::process::id()));
        let paths = Paths::new(tmp.clone());
        let dev = device_id_from("pc");
        assert!(!local_status(&paths, dev.clone()).activated);
        store(&paths, &Saved { code: "MKZ-AAAA-BBBB-CCCC".into(), name: "Sam".into(), last_ok: now() - 3600 }).unwrap();
        let st = local_status(&paths, dev.clone());
        assert!(st.activated && st.name.as_deref() == Some("Sam"));
        store(&paths, &Saved { code: "MKZ-AAAA-BBBB-CCCC".into(), name: "Sam".into(), last_ok: now() - OFFLINE_GRACE_SECS - 1 }).unwrap();
        let st = local_status(&paths, dev.clone());
        assert!(!st.activated && st.message.is_some());
        std::fs::write(saved_file(&paths), r#"{"code":"MKZ.eyJuIjoiUyJ9.c2ln"}"#).unwrap();
        assert!(!local_status(&paths, dev).activated, "0.6.0 codes don't count");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Full flow against a running code server (npx wrangler dev). Runs only when
    /// MIKRAZE_TEST_SERVER and TEST_OWNER_SEED (hex) are set.
    #[tokio::test]
    async fn against_code_server() {
        let (Ok(base), Ok(seed)) = (std::env::var("MIKRAZE_TEST_SERVER"), std::env::var("TEST_OWNER_SEED")) else { return };
        let key = SigningKey::from_bytes(&hex::decode(seed.trim()).unwrap().try_into().unwrap());
        let net = Net::new().unwrap();
        let tmp = std::env::temp_dir().join(format!("mikraze-srv-{}", std::process::id()));
        let friend = Paths::new(tmp.join("friend"));
        let stranger = Paths::new(tmp.join("stranger"));
        let (fdev, sdev) = (device_id_from("friend-pc"), device_id_from("stranger-pc"));

        admin_at(&net, &base, &key, "ping", json!({})).await.unwrap();
        let wrong = SigningKey::from_bytes(&[3u8; 32]);
        assert!(admin_at(&net, &base, &wrong, "list", json!({})).await.is_err(), "other keys can't manage codes");

        let made = admin_at(&net, &base, &key, "create", json!({ "name": "Friend" })).await.unwrap();
        let code = made["code"].as_str().unwrap().to_string();

        let st = activate_at(&friend, &net, &base, &code.to_lowercase(), fdev.clone()).await.unwrap();
        assert!(st.activated && st.name.as_deref() == Some("Friend"));
        let err = activate_at(&stranger, &net, &base, &code, sdev.clone()).await.unwrap_err().to_string();
        assert!(err.contains("another PC"), "{err}");
        assert!(check_at(&friend, &net, &base, fdev.clone()).await.activated);

        let list = admin_at(&net, &base, &key, "list", json!({})).await.unwrap();
        let row = list["codes"].as_array().unwrap().iter().find(|c| c["code"] == code.as_str()).unwrap().clone();
        assert_eq!(row["device"], fdev.as_str());

        admin_at(&net, &base, &key, "revoke", json!({ "code": code })).await.unwrap();
        let st = check_at(&friend, &net, &base, fdev.clone()).await;
        assert!(!st.activated && st.message.unwrap().contains("turned off"));
        assert!(load_saved(&friend).is_none(), "revoked code is forgotten");

        admin_at(&net, &base, &key, "restore", json!({ "code": code })).await.unwrap();
        admin_at(&net, &base, &key, "reset", json!({ "code": code })).await.unwrap();
        assert!(activate_at(&stranger, &net, &base, &code, sdev.clone()).await.unwrap().activated, "reset moves it to a new PC");

        // Server down: stays activated on the grace period.
        let st = check_at(&stranger, &net, "http://127.0.0.1:9", sdev.clone()).await;
        assert!(st.activated && st.offline && st.offline_days_left == Some(5));

        admin_at(&net, &base, &key, "delete", json!({ "code": code })).await.unwrap();
        assert!(!check_at(&stranger, &net, &base, sdev).await.activated);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
