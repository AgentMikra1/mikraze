//! Accounts: Microsoft login (device code flow) and offline profiles for testing.

use crate::net::Net;
use crate::now_secs;
use crate::paths::{ensure_parent, Paths};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

const MS_DEVICE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MS_TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Microsoft,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    /// Minecraft UUID without dashes.
    pub uuid: String,
    pub name: String,
    pub kind: AccountKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refresh_token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access_token: String,
    #[serde(default)]
    pub expires_at: u64,
}

/// What the UI is allowed to see (no tokens).
#[derive(Debug, Clone, Serialize)]
pub struct AccountInfo {
    pub uuid: String,
    pub name: String,
    pub kind: AccountKind,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountStore {
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub active: Option<String>,
}

impl AccountStore {
    pub fn load(paths: &Paths) -> Self {
        std::fs::read(paths.accounts_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, paths: &Paths) -> Result<()> {
        let p = paths.accounts_file();
        ensure_parent(&p)?;
        std::fs::write(p, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
    pub fn info(&self) -> Vec<AccountInfo> {
        self.accounts
            .iter()
            .map(|a| AccountInfo {
                uuid: a.uuid.clone(),
                name: a.name.clone(),
                kind: a.kind.clone(),
                active: self.active.as_deref() == Some(&a.uuid),
            })
            .collect()
    }
    pub fn upsert(&mut self, acc: Account) {
        self.active = Some(acc.uuid.clone());
        match self.accounts.iter_mut().find(|a| a.uuid == acc.uuid) {
            Some(existing) => *existing = acc,
            None => self.accounts.push(acc),
        }
    }
    pub fn remove(&mut self, uuid: &str) {
        self.accounts.retain(|a| a.uuid != uuid);
        if self.active.as_deref() == Some(uuid) {
            self.active = self.accounts.first().map(|a| a.uuid.clone());
        }
    }
    pub fn active_account(&self) -> Option<&Account> {
        let id = self.active.as_ref()?;
        self.accounts.iter().find(|a| &a.uuid == id)
    }
}

/// Same UUID the vanilla server gives an offline player: md5("OfflinePlayer:" + name), version 3.
pub fn offline_uuid(name: &str) -> String {
    let mut b = md5::compute(format!("OfflinePlayer:{name}")).0;
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    hex::encode(b)
}

pub fn offline_account(name: &str) -> Result<Account> {
    let name = name.trim();
    if name.len() < 3 || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("Name must be 3-16 letters, numbers or _");
    }
    Ok(Account {
        uuid: offline_uuid(name),
        name: name.to_string(),
        kind: AccountKind::Offline,
        refresh_token: String::new(),
        access_token: String::new(),
        expires_at: 0,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct MsToken {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

pub async fn start_device_login(net: &Net, client_id: &str) -> Result<DeviceCode> {
    if client_id.trim().is_empty() {
        bail!("Add your Azure client ID in Settings first.");
    }
    let resp = net
        .client
        .post(MS_DEVICE)
        .form(&[("client_id", client_id.trim()), ("scope", SCOPE)])
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("Microsoft rejected the client ID ({}): {}", resp.status(), resp.text().await.unwrap_or_default());
    }
    Ok(resp.json().await?)
}

/// Waits until the user finishes signing in on the Microsoft page, then logs into Minecraft.
pub async fn finish_device_login(net: &Net, client_id: &str, code: &DeviceCode) -> Result<Account> {
    let deadline = now_secs() + code.expires_in;
    let mut interval = code.interval.max(2);
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        if now_secs() > deadline {
            bail!("The login code expired. Try again.");
        }
        let t: MsToken = net
            .client
            .post(MS_TOKEN)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id.trim()),
                ("device_code", code.device_code.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;
        match t.error.as_deref() {
            None => {
                let ms = t.access_token.ok_or_else(|| anyhow!("no access token"))?;
                return minecraft_login(net, &ms, t.refresh_token.unwrap_or_default()).await;
            }
            Some("authorization_pending") => continue,
            Some("slow_down") => interval += 5,
            Some("authorization_declined") => bail!("Login was cancelled."),
            Some("expired_token") => bail!("The login code expired. Try again."),
            Some(other) => bail!("{other}: {}", t.error_description.unwrap_or_default()),
        }
    }
}

/// Refreshes the Minecraft token when it's about to run out.
pub async fn ensure_fresh(net: &Net, client_id: &str, acc: &Account) -> Result<Option<Account>> {
    if acc.kind != AccountKind::Microsoft || acc.expires_at > now_secs() + 120 {
        return Ok(None);
    }
    let t: MsToken = net
        .client
        .post(MS_TOKEN)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id.trim()),
            ("refresh_token", acc.refresh_token.as_str()),
            ("scope", SCOPE),
        ])
        .send()
        .await?
        .json()
        .await?;
    if let Some(e) = t.error {
        bail!("Microsoft session expired ({e}). Sign in again.");
    }
    let ms = t.access_token.ok_or_else(|| anyhow!("no access token"))?;
    let refresh = t.refresh_token.unwrap_or_else(|| acc.refresh_token.clone());
    Ok(Some(minecraft_login(net, &ms, refresh).await?))
}

async fn post_json(net: &Net, url: &str, body: serde_json::Value) -> Result<(reqwest::StatusCode, serde_json::Value)> {
    let resp = net.client.post(url).header("Accept", "application/json").json(&body).send().await?;
    let status = resp.status();
    let v = resp.json().await.unwrap_or(serde_json::Value::Null);
    Ok((status, v))
}

async fn minecraft_login(net: &Net, ms_token: &str, refresh_token: String) -> Result<Account> {
    let (s, xbl) = post_json(
        net,
        XBL,
        json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={ms_token}")},
               "RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"}),
    )
    .await?;
    if !s.is_success() {
        bail!("Xbox Live login failed ({s})");
    }
    let xbl_token = xbl["Token"].as_str().ok_or_else(|| anyhow!("no Xbox token"))?;
    let uhs = xbl["DisplayClaims"]["xui"][0]["uhs"].as_str().ok_or_else(|| anyhow!("no user hash"))?;

    let (s, xsts) = post_json(
        net,
        XSTS,
        json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[xbl_token]},
               "RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"}),
    )
    .await?;
    if !s.is_success() {
        match xsts["XErr"].as_u64() {
            Some(2148916233) => bail!("This Microsoft account has no Xbox profile. Sign in at minecraft.net once first."),
            Some(2148916235) => bail!("Xbox Live isn't available in your country."),
            Some(2148916236) | Some(2148916237) => bail!("This account needs adult verification on xbox.com."),
            Some(2148916238) => bail!("This is a child account. An adult needs to add it to a Microsoft family."),
            _ => bail!("Xbox security token failed ({s})"),
        }
    }
    let xsts_token = xsts["Token"].as_str().ok_or_else(|| anyhow!("no XSTS token"))?;

    let (s, mc) = post_json(net, MC_LOGIN, json!({"identityToken": format!("XBL3.0 x={uhs};{xsts_token}")})).await?;
    if s.as_u16() == 403 {
        bail!("Minecraft refused this app (403). Your Azure app hasn't been approved for the Minecraft API yet.");
    }
    if !s.is_success() {
        bail!("Minecraft login failed ({s})");
    }
    let access = mc["access_token"].as_str().ok_or_else(|| anyhow!("no Minecraft token"))?.to_string();
    let expires_in = mc["expires_in"].as_u64().unwrap_or(86400);

    let resp = net.client.get(MC_PROFILE).bearer_auth(&access).send().await?;
    if resp.status().as_u16() == 404 {
        bail!("This account doesn't own Minecraft: Java Edition.");
    }
    let profile: serde_json::Value = resp.error_for_status()?.json().await?;
    Ok(Account {
        uuid: profile["id"].as_str().unwrap_or_default().to_string(),
        name: profile["name"].as_str().unwrap_or_default().to_string(),
        kind: AccountKind::Microsoft,
        refresh_token,
        access_token: access,
        expires_at: now_secs() + expires_in,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_uuid_matches_vanilla() {
        // Vanilla's UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }
    #[test]
    fn offline_name_rules() {
        assert!(offline_account("ab").is_err());
        assert!(offline_account("Mikra_01").is_ok());
        assert!(offline_account("bad name").is_err());
    }
}
