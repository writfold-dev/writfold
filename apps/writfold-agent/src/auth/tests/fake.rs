//! A fake issuer on loopback: the token endpoint (code, refresh and key
//! exchange) and the device endpoints. It records what it was sent.
use crate::auth::jwt;
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const CODE: &str = "good-code";
pub const MINTED: &str = "sk-MINTED-0123456789";
pub const REFRESH: &str = "rt-FIRST-0123456789";

pub struct Issuer {
    pub base: String,
    pub seen: Arc<Mutex<Vec<(String, String)>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Issuer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Issuer {
    /// The bodies posted to `path`, in order.
    pub fn bodies(&self, path: &str) -> Vec<String> {
        let seen = self.seen.lock().map(|s| s.clone()).unwrap_or_default();
        seen.into_iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b)
            .collect()
    }
}

pub fn id_token(exp: u64) -> String {
    jwt::token(&json!({"exp": exp, "email": "me@example.invalid"}))
}

fn answer(path: &str, body: &str, polls: &AtomicUsize, exp: u64) -> (u16, String) {
    let has = |part: &str| body.contains(part);
    match path {
        "/oauth/token" if has("grant_type=authorization_code") && has(&format!("code={CODE}")) => (
            200,
            json!({"id_token": id_token(exp), "refresh_token": REFRESH}).to_string(),
        ),
        "/oauth/token" if has("grant_type=authorization_code") => {
            (400, r#"{"error":"invalid_grant"}"#.into())
        }
        "/oauth/token" if has("grant_type=refresh_token") => {
            (200, json!({"id_token": id_token(exp + 7200)}).to_string())
        }
        "/oauth/token" if has("requested_token=openai-api-key") => {
            (200, json!({"access_token": MINTED}).to_string())
        }
        "/api/accounts/deviceauth/usercode" => (
            200,
            json!({"device_auth_id": "dev-1", "user_code": "ABCD-1234", "interval": "0"})
                .to_string(),
        ),
        "/api/accounts/deviceauth/token" if polls.fetch_add(1, Ordering::Relaxed) < 2 => {
            (403, "{}".into())
        }
        "/api/accounts/deviceauth/token" => (
            200,
            json!({"authorization_code": CODE, "code_verifier": "v", "code_challenge": "c"})
                .to_string(),
        ),
        _ => (404, "{}".into()),
    }
}

/// Start it; ID tokens it issues expire at `exp`.
pub fn start(exp: u64) -> Result<Issuer, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (seen, stop) = (
        Arc::new(Mutex::new(Vec::new())),
        Arc::new(AtomicBool::new(false)),
    );
    let (log, halt) = (seen.clone(), stop.clone());
    std::thread::spawn(move || {
        let polls = AtomicUsize::new(0);
        while !halt.load(Ordering::Relaxed) {
            let Ok((mut socket, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            };
            let _ = socket.set_nonblocking(false);
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = socket.read(&mut chunk) {
                raw.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&raw).into_owned();
                let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let want = head
                        .to_lowercase()
                        .split("content-length:")
                        .nth(1)
                        .and_then(|v| v.split("\r\n").next()?.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    body.len() >= want
                });
                if n == 0 || done {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&raw).into_owned();
            let path = text.split(' ').nth(1).unwrap_or("").to_owned();
            let body = text
                .split_once("\r\n\r\n")
                .map_or("", |(_, b)| b)
                .to_owned();
            let (status, reply) = answer(&path, &body, &polls, exp);
            if let Ok(mut log) = log.lock() {
                log.push((path, body));
            }
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(reply.as_bytes());
        }
    });
    Ok(Issuer {
        base: format!("http://127.0.0.1:{port}"),
        seen,
        stop,
    })
}
