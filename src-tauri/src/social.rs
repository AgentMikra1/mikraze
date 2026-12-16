//! Mikraze Friends in the launcher: one WebSocket to the Mikraze server (see server/social.js),
//! kept open in the background. Everything the server says goes to the window as a "social"
//! event; the window sends with `social_send`. The connection follows the selected account and
//! reconnects by itself.

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
pub struct Social {
    tx: Mutex<Option<mpsc::UnboundedSender<String>>>,
    status: Mutex<Status>,
    /// Bumped to make the loop drop the connection and start over (account switched).
    generation: std::sync::atomic::AtomicU64,
}

#[derive(Clone, Serialize, Default)]
pub struct Status {
    /// "connecting", "online", "offline" (no network) or "unavailable" (no login for it).
    pub state: String,
    pub message: String,
    pub name: String,
    pub uuid: String,
}

/// Who the launcher is signed in as and the cosmetics/friends token, or why not.
pub struct Login {
    pub uuid: String,
    pub name: String,
    pub token: String,
    pub server: String,
}

impl Social {
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn send(&self, text: String) -> bool {
        match self.tx.lock().unwrap().as_ref() {
            Some(tx) => tx.send(text).is_ok(),
            None => false,
        }
    }

    pub fn reconnect(&self) {
        self.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(tx) = self.tx.lock().unwrap().take() {
            drop(tx);
        }
    }

    fn set(&self, app: &AppHandle, s: Status) {
        *self.status.lock().unwrap() = s.clone();
        let _ = app.emit("social-status", s);
    }
}

/// Runs for as long as the launcher is open.
pub fn start<F, Fut>(app: AppHandle, login: F)
where
    F: Fn(AppHandle) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<Login, String>> + Send,
{
    tauri::async_runtime::spawn(async move {
        let mut backoff = 2u64;
        loop {
            let social = app.state::<std::sync::Arc<Social>>().inner().clone();
            let generation = social.generation.load(std::sync::atomic::Ordering::SeqCst);
            let lg = match login(app.clone()).await {
                Ok(l) => l,
                Err(why) => {
                    social.set(&app, Status { state: "unavailable".into(), message: why, ..Default::default() });
                    wait_or_reconnect(&social, generation, 60).await;
                    continue;
                }
            };
            social.set(&app, Status { state: "connecting".into(), message: String::new(), name: lg.name.clone(), uuid: lg.uuid.clone() });
            let url = format!(
                "{}/social?client=launcher&uuid={}&name={}&token={}",
                lg.server.replacen("http", "ws", 1),
                lg.uuid,
                urlencoding::encode(&lg.name),
                urlencoding::encode(&lg.token)
            );
            let conn = tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(url)).await;
            let (ws, _) = match conn {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => {
                    let msg = match &e {
                        tokio_tungstenite::tungstenite::Error::Http(r) if r.status().as_u16() == 403 => "This Minecraft account belongs to another Mikraze user.".to_string(),
                        tokio_tungstenite::tungstenite::Error::Http(r) if r.status().as_u16() == 401 => "Your Mikraze login expired. Restart the launcher.".to_string(),
                        tokio_tungstenite::tungstenite::Error::Http(r) if r.status().as_u16() == 501 => "Friends aren't switched on on the Mikraze server yet.".to_string(),
                        _ => "Can't reach the Mikraze server. Trying again…".to_string(),
                    };
                    social.set(&app, Status { state: "offline".into(), message: msg, name: lg.name.clone(), uuid: lg.uuid.clone() });
                    wait_or_reconnect(&social, generation, backoff).await;
                    backoff = (backoff * 2).min(120);
                    continue;
                }
                Err(_) => {
                    social.set(&app, Status { state: "offline".into(), message: "Can't reach the Mikraze server. Trying again…".into(), name: lg.name.clone(), uuid: lg.uuid.clone() });
                    wait_or_reconnect(&social, generation, backoff).await;
                    backoff = (backoff * 2).min(120);
                    continue;
                }
            };
            backoff = 2;
            let (mut sink, mut stream) = ws.split();
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();
            *social.tx.lock().unwrap() = Some(tx);
            social.set(&app, Status { state: "online".into(), message: String::new(), name: lg.name.clone(), uuid: lg.uuid.clone() });
            let mut ping = tokio::time::interval(Duration::from_secs(30));
            ping.tick().await;
            loop {
                tokio::select! {
                    out = rx.recv() => match out {
                        Some(text) => { if sink.send(Message::text(text)).await.is_err() { break; } }
                        None => break, // reconnect() dropped the sender
                    },
                    msg = stream.next() => match msg {
                        Some(Ok(Message::Text(t))) => {
                            if let Ok(v) = serde_json::from_str::<Value>(t.as_str()) {
                                let _ = app.emit("social", v);
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        _ => {}
                    },
                    _ = ping.tick() => {
                        if sink.send(Message::text("{\"t\":\"ping\"}")).await.is_err() { break; }
                    }
                }
                if social.generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
                    break;
                }
            }
            let _ = sink.close().await;
            *social.tx.lock().unwrap() = None;
            social.set(&app, Status { state: "connecting".into(), message: String::new(), name: lg.name.clone(), uuid: lg.uuid.clone() });
            tokio::time::sleep(Duration::from_millis(800)).await;
        }
    });
}

async fn wait_or_reconnect(social: &Social, generation: u64, secs: u64) {
    for _ in 0..secs * 4 {
        if social.generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}
