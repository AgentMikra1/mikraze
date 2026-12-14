//! Playtime per profile.
//!
//! Games started directly: Mikraze adds the time when the game closes. If Mikraze quit itself after
//! launching ("Close" mode) it can't see the game end, so it leaves a small session file; next start
//! it counts up to the last write of the game's `logs/latest.log`. Games started through Prism are
//! counted by Prism; `total` adds Prism's number.

use crate::paths::Paths;
use crate::profiles::{self, Profile};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct Session {
    started: u64,
}

fn session_file(paths: &Paths, id: &str) -> PathBuf {
    paths.instance(id).join("play-session.json")
}

/// Adds seconds to a profile and saves it.
pub fn add(paths: &Paths, id: &str, secs: u64) {
    if secs == 0 {
        return;
    }
    if let Ok(mut p) = profiles::load(paths, id) {
        p.play_seconds += secs;
        let _ = profiles::save(paths, &p);
    }
}

/// Mikraze is about to quit while the game keeps running: remember when it started.
pub fn start_unwatched(paths: &Paths, id: &str, started: u64) {
    let _ = std::fs::write(session_file(paths, id), serde_json::to_vec(&Session { started }).unwrap_or_default());
}

/// On launcher start: count sessions Mikraze couldn't watch, using the game log's last write as the end.
pub fn settle_unwatched(paths: &Paths) {
    for p in profiles::list(paths) {
        let f = session_file(paths, &p.id);
        let Some(s) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Session>(&b).ok()) else { continue };
        let log = paths.game_dir(&p.id).join("logs").join("latest.log");
        let end = std::fs::metadata(&log)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        // If the game is still running the log keeps changing: check again next time.
        if let Some(end) = end {
            if crate::now_secs().saturating_sub(end) < 120 {
                continue;
            }
            if end > s.started {
                // Cap at a day, in case the log was touched much later by something else.
                add(paths, &p.id, (end - s.started).min(24 * 3600));
            }
        }
        let _ = std::fs::remove_file(f);
    }
}

/// Mikraze's own count plus Prism's, in seconds.
pub fn total(profile: &Profile, prism: Option<&crate::prism::PrismInfo>) -> u64 {
    profile.play_seconds + prism.map(|i| crate::prism::played_seconds(i, profile)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Renderer;

    #[test]
    fn unwatched_session_counts_until_last_log_write() {
        let dir = std::env::temp_dir().join(format!("mkz-play-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(&dir);
        let p = Profile::new("Test", "1.21.11", "0.20.1", Renderer::Auto, 4096);
        profiles::save(&paths, &p).unwrap();
        let logs = paths.game_dir(&p.id).join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let log = logs.join("latest.log");
        std::fs::write(&log, "x").unwrap();
        // pretend the log was last written 10 minutes ago and the game started 70 minutes ago
        let now = crate::now_secs();
        let f = std::fs::File::options().write(true).open(&log).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(now - 600)).unwrap();
        start_unwatched(&paths, &p.id, now - 4200);
        settle_unwatched(&paths);
        assert_eq!(profiles::load(&paths, &p.id).unwrap().play_seconds, 3600);
        assert!(!session_file(&paths, &p.id).exists());
        add(&paths, &p.id, 30);
        assert_eq!(profiles::load(&paths, &p.id).unwrap().play_seconds, 3630);
        let _ = std::fs::remove_dir_all(dir);
    }
}
