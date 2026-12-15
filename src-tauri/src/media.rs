//! A tiny video server for the in-launcher player.
//!
//! Listens on 127.0.0.1 only (nothing outside this PC can reach it), needs a random secret in every
//! address, and only serves files the launcher listed as replay videos. Supports byte ranges, so
//! seeking works. Plain std threads: one short-lived thread per request.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Media {
    pub port: u16,
    token: String,
    files: Mutex<HashMap<String, PathBuf>>,
}

impl Media {
    pub fn start() -> std::io::Result<Arc<Media>> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let token: String = {
            use rand::RngCore;
            let mut b = [0u8; 16];
            rand::thread_rng().fill_bytes(&mut b);
            hex::encode(b)
        };
        let media = Arc::new(Media { port, token, files: Mutex::new(HashMap::new()) });
        let m = media.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let m = m.clone();
                std::thread::spawn(move || {
                    let _ = m.serve(stream);
                });
            }
        });
        Ok(media)
    }

    /// Allows a file and returns its address.
    pub fn url_for(&self, path: &std::path::Path) -> String {
        use sha1::{Digest, Sha1};
        let id = hex::encode(Sha1::digest(path.to_string_lossy().as_bytes()));
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.files.lock().unwrap().insert(id.clone(), path.to_path_buf());
        format!("http://127.0.0.1:{}/{}/{id}.{ext}", self.port, self.token)
    }

    fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut request = String::new();
        reader.read_line(&mut request)?;
        let mut range: Option<(u64, Option<u64>)> = None;
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
                break;
            }
            let lower = h.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("range:") {
                if let Some(spec) = v.trim().strip_prefix("bytes=") {
                    let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                    if let Ok(a) = a.trim().parse::<u64>() {
                        range = Some((a, b.trim().parse::<u64>().ok()));
                    }
                }
            }
        }
        let mut parts = request.split_whitespace();
        let method = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");
        let fail = |s: &mut TcpStream, code: &str| s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
        if method != "GET" && method != "HEAD" {
            return fail(&mut stream, "405 Method Not Allowed");
        }
        // /<token>/<id>.<ext>
        let mut seg = target.trim_start_matches('/').splitn(2, '/');
        let (tok, file) = (seg.next().unwrap_or(""), seg.next().unwrap_or(""));
        if tok != self.token {
            return fail(&mut stream, "403 Forbidden");
        }
        let id = file.split('.').next().unwrap_or("");
        let Some(path) = self.files.lock().unwrap().get(id).cloned() else { return fail(&mut stream, "404 Not Found") };
        let Ok(mut f) = std::fs::File::open(&path) else { return fail(&mut stream, "404 Not Found") };
        let len = f.metadata()?.len();
        let ctype = match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("webm") => "video/webm",
            Some("mov") => "video/quicktime",
            _ => "video/mp4",
        };
        let (start, end, status) = match range {
            Some((a, b)) if a < len => (a, b.unwrap_or(len - 1).min(len - 1), "206 Partial Content"),
            Some(_) => {
                return stream.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
            }
            None => (0, len.saturating_sub(1), "200 OK"),
        };
        let count = if len == 0 { 0 } else { end - start + 1 };
        let mut head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nAccept-Ranges: bytes\r\nContent-Length: {count}\r\nCache-Control: no-store\r\nConnection: close\r\n"
        );
        if status.starts_with("206") {
            head.push_str(&format!("Content-Range: bytes {start}-{end}/{len}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes())?;
        if method == "HEAD" || count == 0 {
            return Ok(());
        }
        f.seek(SeekFrom::Start(start))?;
        let mut left = count;
        let mut buf = vec![0u8; 256 * 1024];
        while left > 0 {
            let want = left.min(buf.len() as u64) as usize;
            let n = f.read(&mut buf[..want])?;
            if n == 0 {
                break;
            }
            stream.write_all(&buf[..n])?; // the player hanging up mid-file is normal (seeking)
            left -= n as u64;
        }
        Ok(())
    }
}
