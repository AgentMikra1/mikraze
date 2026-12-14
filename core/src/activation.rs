//! Invite-only activation.
//!
//! Each PC has a Device ID (a hash of the machine's own ID, so nothing personal is sent).
//! The owner turns a tester's Device ID + name into an activation code by signing it with a
//! private key that only exists on the owner's PC. The launcher checks the signature with the
//! public key that was baked in when the release was built. A code only works on the PC it was
//! made for, so passing it on to someone else does nothing.

use crate::paths::{ensure_parent, Paths};
use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Public key (64 hex chars) baked in by the release build. Unset = activation is off (dev builds).
pub const BUILT_IN_PUBKEY: Option<&str> = option_env!("MIKRAZE_ACTIVATION_PUBKEY");
const CONTEXT: &str = "mikraze-activation-v1";

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// This build is invite-only.
    pub required: bool,
    pub activated: bool,
    pub owner: bool,
    pub name: Option<String>,
    pub device_id: String,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    /// Tester's name (shown on their launcher).
    n: String,
    /// Device ID the code is for.
    d: String,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    code: String,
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

fn message(claims_b64: &str) -> Vec<u8> {
    format!("{CONTEXT}.{claims_b64}").into_bytes()
}

/// Checks a code against a public key and device. Returns the tester's name.
fn verify_with(key: &VerifyingKey, code: &str, device: &str) -> Result<String> {
    let code = code.trim();
    let rest = code.strip_prefix("MKZ.").ok_or_else(|| anyhow!("That isn't a Mikraze activation code."))?;
    let (claims_b64, sig_b64) = rest.split_once('.').ok_or_else(|| anyhow!("The code is incomplete. Copy the whole thing."))?;
    let sig_bytes: [u8; 64] = B64
        .decode(sig_b64)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| anyhow!("The code is incomplete. Copy the whole thing."))?;
    key.verify(&message(claims_b64), &Signature::from_bytes(&sig_bytes))
        .map_err(|_| anyhow!("This code isn't valid."))?;
    let claims: Claims = serde_json::from_slice(&B64.decode(claims_b64)?)?;
    if claims.d != device {
        bail!("This code was made for a different PC. Ask for a code for your Device ID.");
    }
    Ok(claims.n)
}

fn sign_with(key: &SigningKey, name: &str, device: &str) -> Result<String> {
    let claims = Claims { n: name.trim().chars().take(40).collect(), d: device.to_string() };
    let claims_b64 = B64.encode(serde_json::to_vec(&claims)?);
    let sig = key.sign(&message(&claims_b64));
    Ok(format!("MKZ.{claims_b64}.{}", B64.encode(sig.to_bytes())))
}

// ---------- owner key (only on the owner's PC) ----------

pub fn owner_key_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mikraze-keys").join("activation.key"))
}

/// The owner's signing key, if this PC has it and it matches this build.
fn owner_key() -> Option<SigningKey> {
    let txt = std::fs::read_to_string(owner_key_file()?).ok()?;
    let seed: [u8; 32] = hex::decode(txt.trim()).ok()?.try_into().ok()?;
    let key = SigningKey::from_bytes(&seed);
    match pubkey() {
        Some(p) if key.verifying_key() == p => Some(key),
        _ => None,
    }
}

/// Makes an activation code for a tester. Only works on the owner's PC.
pub fn create_code(name: &str, device_input: &str) -> Result<String> {
    let key = owner_key().ok_or_else(|| anyhow!("Only the owner's PC (with the activation key) can make codes."))?;
    if name.trim().is_empty() {
        bail!("Add the tester's name so you know whose code it is.");
    }
    sign_with(&key, name, &normalize_device_id(device_input)?)
}

// ---------- this launcher ----------

fn saved_file(paths: &Paths) -> PathBuf {
    paths.root.join("activation.json")
}

pub fn status(paths: &Paths) -> Status {
    let device_id = device_id();
    let Some(key) = pubkey() else {
        return Status { required: false, activated: true, owner: false, name: None, device_id };
    };
    if owner_key().is_some() {
        return Status { required: true, activated: true, owner: true, name: Some("Owner".into()), device_id };
    }
    let saved: Option<Saved> = std::fs::read(saved_file(paths)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let name = saved.and_then(|s| verify_with(&key, &s.code, &device_id).ok());
    Status { required: true, activated: name.is_some(), owner: false, name, device_id }
}

pub fn activate(paths: &Paths, code: &str) -> Result<Status> {
    let key = pubkey().ok_or_else(|| anyhow!("This build doesn't need activation."))?;
    let device = device_id();
    verify_with(&key, code, &device)?;
    let f = saved_file(paths);
    ensure_parent(&f)?;
    std::fs::write(&f, serde_json::to_vec_pretty(&Saved { code: code.trim().to_string() })?).context("saving activation")?;
    Ok(status(paths))
}

/// Refuses an action when this launcher isn't activated.
pub fn require(paths: &Paths) -> Result<()> {
    if status(paths).activated {
        Ok(())
    } else {
        bail!("Mikraze isn't activated on this PC yet.")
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
    fn codes_only_work_on_their_own_pc() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let pubk = key.verifying_key();
        let friend = device_id_from("friend-pc");
        let stranger = device_id_from("stranger-pc");
        let code = sign_with(&key, "Steve", &friend).unwrap();
        assert_eq!(verify_with(&pubk, &code, &friend).unwrap(), "Steve");
        assert!(verify_with(&pubk, &code, &stranger).unwrap_err().to_string().contains("different PC"));
        // Tampering: swap in the stranger's device ID while keeping the signature.
        let parts: Vec<&str> = code.split('.').collect();
        let forged_claims = B64.encode(serde_json::to_vec(&Claims { n: "Steve".into(), d: stranger.clone() }).unwrap());
        let forged = format!("MKZ.{forged_claims}.{}", parts[2]);
        assert!(verify_with(&pubk, &forged, &stranger).unwrap_err().to_string().contains("isn't valid"));
        // A code signed with a different key is rejected.
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let fake = sign_with(&other, "Steve", &friend).unwrap();
        assert!(verify_with(&pubk, &fake, &friend).is_err());
        assert!(verify_with(&pubk, "hello", &friend).is_err());
        assert!(verify_with(&pubk, &code[..code.len() - 10], &friend).is_err());
    }

    #[test]
    fn works_with_keys_made_by_node() {
        // Generated with node's crypto.generateKeyPairSync('ed25519'), as the setup script does.
        let seed = std::env::var("NODE_SEED").ok();
        let pubhex = std::env::var("NODE_PUB").ok();
        if let (Some(seed), Some(pubhex)) = (seed, pubhex) {
            let sk = SigningKey::from_bytes(&hex::decode(seed).unwrap().try_into().unwrap());
            assert_eq!(hex::encode(sk.verifying_key().to_bytes()), pubhex);
        }
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    /// Runs only when built with MIKRAZE_ACTIVATION_PUBKEY (like a release) and OWNER_SEED set.
    #[test]
    fn owner_makes_code_tester_activates() {
        let (Some(_), Ok(seed)) = (BUILT_IN_PUBKEY, std::env::var("OWNER_SEED")) else { return };
        let tmp = std::env::temp_dir().join(format!("mikraze-act-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = Paths::new(tmp.join("data"));
        std::env::set_var("HOME", tmp.join("home"));
        std::env::set_var("USERPROFILE", tmp.join("home"));

        // Owner PC: key present -> unlocked, can make codes.
        let keyfile = owner_key_file().unwrap();
        std::fs::create_dir_all(keyfile.parent().unwrap()).unwrap();
        std::fs::write(&keyfile, &seed).unwrap();
        let s = status(&paths);
        assert!(s.required && s.activated && s.owner);
        let code = create_code("Friend", &s.device_id).unwrap();
        assert!(create_code("Friend", "nope").is_err());

        // Tester PC (no key): locked until the code is entered, then stays activated.
        std::fs::remove_file(&keyfile).unwrap();
        assert!(!status(&paths).activated);
        assert!(require(&paths).is_err());
        assert!(activate(&paths, "MKZ.garbage.x").is_err());
        let after = activate(&paths, &code).unwrap();
        assert!(after.activated && !after.owner);
        assert_eq!(after.name.as_deref(), Some("Friend"));
        assert!(status(&paths).activated, "survives a restart");
        assert!(create_code("x", &after.device_id).is_err(), "testers can't make codes");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
