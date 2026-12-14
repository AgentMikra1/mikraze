use crate::paths::ensure_parent;
use anyhow::{anyhow, bail, Context, Result};
use futures::{stream, StreamExt};
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PARALLEL_DOWNLOADS: usize = 16;

#[derive(Clone)]
pub struct Net {
    pub client: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct DlItem {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub executable: bool,
}

impl Net {
    pub fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            // Modrinth asks every app to send a unique user agent.
            .user_agent(concat!("mikraze/", env!("CARGO_PKG_VERSION"), " (personal launcher)"))
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(300))
            .build()?;
        Ok(Self { client })
    }

    pub async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let resp = self.client.get(url).send().await.with_context(|| format!("GET {url}"))?;
        let status = resp.status();
        if !status.is_success() {
            bail!("GET {url} failed: HTTP {status}");
        }
        resp.json::<T>().await.with_context(|| format!("parsing {url}"))
    }

    /// Downloads one file, skipping it when a file with the right hash is already there.
    pub async fn download(&self, item: &DlItem) -> Result<()> {
        if item.path.exists() {
            match &item.sha1 {
                None => return Ok(()),
                Some(want) => {
                    if file_sha1(&item.path).await.as_deref() == Some(want.as_str()) {
                        return Ok(());
                    }
                }
            }
        }
        let mut last_err = anyhow!("no attempts");
        for attempt in 0..3 {
            match self.try_download(item).await {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = e;
                    tokio::time::sleep(std::time::Duration::from_millis(400 * (attempt + 1))).await;
                }
            }
        }
        Err(last_err)
    }

    async fn try_download(&self, item: &DlItem) -> Result<()> {
        let resp = self.client.get(&item.url).send().await?;
        if !resp.status().is_success() {
            bail!("download {} failed: HTTP {}", item.url, resp.status());
        }
        let bytes = resp.bytes().await?;
        if let Some(want) = &item.sha1 {
            let got = hex::encode(Sha1::digest(&bytes));
            if !got.eq_ignore_ascii_case(want) {
                bail!("hash mismatch for {}", item.url);
            }
        }
        ensure_parent(&item.path)?;
        let tmp = item.path.with_extension("part");
        tokio::fs::write(&tmp, &bytes).await?;
        tokio::fs::rename(&tmp, &item.path).await?;
        #[cfg(unix)]
        if item.executable {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&item.path, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }

    /// Downloads many files in parallel. `on_progress(done, total)` is called after each file.
    pub async fn download_all<F>(&self, items: Vec<DlItem>, on_progress: F) -> Result<()>
    where
        F: Fn(u64, u64) + Send + Sync,
    {
        let total = items.len() as u64;
        let done = AtomicU64::new(0);
        on_progress(0, total);
        let results: Vec<Result<()>> = stream::iter(items.into_iter())
            .map(|item| {
                let done = &done;
                let on_progress = &on_progress;
                async move {
                    let r = self.download(&item).await.with_context(|| format!("{}", item.url));
                    let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                    on_progress(d, total);
                    r
                }
            })
            .buffer_unordered(PARALLEL_DOWNLOADS)
            .collect()
            .await;
        for r in results {
            r?;
        }
        Ok(())
    }
}

pub async fn file_sha1(path: &Path) -> Option<String> {
    let bytes = tokio::fs::read(path).await.ok()?;
    Some(hex::encode(Sha1::digest(&bytes)))
}
