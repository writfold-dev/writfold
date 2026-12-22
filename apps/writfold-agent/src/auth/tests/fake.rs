//! A fake issuer on loopback that behaves as the documented one: it
//! registers a client on the first sign-in, signs id tokens with a
//! throwaway key, replaces the refresh token each time, and revokes. It
//! records what it was sent.
use crate::auth::b64;
use crate::auth::oauth::PLAN;
use ring::signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair, RsaPublicKeyComponents};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const CODE: &str = "good-code";
pub const ISSUED: &str = "oaiapp_ISSUED";
pub const ACCESS: &str = "at-ACCESS-0123456789";
pub const REFRESH: &str = "rt-FIRST-0123456789";
pub const TOKEN: &str = "/api/accounts/oauth/token";
pub const REVOKE: &str = "/api/accounts/oauth/revoke";
/// Made for these tests; it guards nothing.
const KEY: &[u8] = include_bytes!("fixtures/test-only.der");

/// What the issuer says next.
#[derive(Clone, Debug)]
pub struct Says {
    pub subject: String,
    pub scope: String,
    /// The nonce put in the id token; the one asked for when `None`.
    pub nonce: Option<String>,
    /// A refresh is refused with this code.
    pub refuse: Option<&'static str>,
    /// The callback's client ID; `None` leaves it out.
    pub client: Option<String>,
    /// How long a refresh takes, for races.
    pub slow: std::time::Duration,
}

#[derive(Default)]
struct Asked {
    nonce: String,
    client: String,
    renewed: usize,
}

pub struct Issuer {
    pub base: String,
    pub seen: Arc<Mutex<Vec<(String, String)>>>,
    pub says: Arc<Mutex<Says>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Issuer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Issuer {
    /// The bodies (or queries) sent to `path`, in order.
    pub fn bodies(&self, path: &str) -> Vec<String> {
        let seen = self.seen.lock().map(|s| s.clone()).unwrap_or_default();
        seen.into_iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b)
            .collect()
    }

    pub fn say(&self, change: impl FnOnce(&mut Says)) {
        if let Ok(mut says) = self.says.lock() {
            change(&mut says);
        }
    }
}

pub fn sign(claims: &Value, head: &Value) -> Result<String, String> {
    let key = RsaKeyPair::from_der(KEY).map_err(|e| e.to_string())?;
    let signed = format!(
        "{}.{}",
        b64::encode(head.to_string().as_bytes()),
        b64::encode(claims.to_string().as_bytes())
    );
    let mut signature = vec![0; key.public().modulus_len()];
    let random = ring::rand::SystemRandom::new();
    key.sign(
        &RSA_PKCS1_SHA256,
        &random,
        signed.as_bytes(),
        &mut signature,
    )
    .map_err(|e| e.to_string())?;
    Ok(format!("{signed}.{}", b64::encode(&signature)))
}

pub fn keys() -> Result<Value, String> {
    let key = RsaKeyPair::from_der(KEY).map_err(|e| e.to_string())?;
    let public = RsaPublicKeyComponents::<Vec<u8>>::from(key.public_key());
    Ok(json!({"keys": [
        {"kty": "RSA", "kid": "other", "n": "AQAB", "e": "AQAB"},
        {"kty": "RSA", "kid": "test", "alg": "RS256",
         "n": b64::encode(&public.n), "e": b64::encode(&public.e)}]}))
}

pub fn param(query: &str, name: &str) -> String {
    let query = query.split_once('?').map_or(query, |(_, q)| q);
    let found = query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == name);
    found
        .map(|(_, v)| v.replace("%3A", ":").replace("%2F", "/"))
        .unwrap_or_default()
}

fn tokens(base: &str, asked: &mut Asked, says: &Says, body: &str) -> (u16, String) {
    let has = |part: &str| body.contains(part);
    if has("grant_type=refresh_token") {
        std::thread::sleep(says.slow);
        if let Some(code) = says.refuse {
            return (400, json!({"error": {"code": code}}).to_string());
        }
        // Each refresh token is good once.
        let want = match asked.renewed {
            0 => REFRESH.to_owned(),
            n => format!("rt-{n}"),
        };
        if !has(&format!("refresh_token={want}")) {
            return (400, r#"{"error":"refresh_token_reused"}"#.into());
        }
        asked.renewed += 1;
        let n = asked.renewed;
        return (
            200,
            json!({"access_token": format!("at-{n}"), "refresh_token": format!("rt-{n}"),
                   "expires_in": 3600, "scope": says.scope})
            .to_string(),
        );
    }
    if !has(&format!("code={CODE}")) || !has(&format!("client_id={}", asked.client)) {
        return (400, r#"{"error":"invalid_grant"}"#.into());
    }
    let nonce = says.nonce.clone().unwrap_or_else(|| asked.nonce.clone());
    let claims = json!({"iss": base, "aud": asked.client, "exp": u64::MAX / 4, "nonce": nonce,
                        "sub": says.subject, "email": "me@example.invalid"});
    let token = sign(&claims, &json!({"alg": "RS256", "kid": "test"})).unwrap_or_default();
    (
        200,
        json!({"access_token": ACCESS, "refresh_token": REFRESH, "id_token": token,
               "expires_in": 3600, "scope": says.scope})
        .to_string(),
    )
}

/// The status, an extra header and the body of one answer.
fn answer(
    base: &str,
    (path, body): (&str, &str),
    asked: &mut Asked,
    says: &Says,
) -> (u16, String, String) {
    match path {
        "/api/accounts/authorize" => {
            asked.nonce = param(body, "nonce");
            asked.client = match param(body, "client_id").as_str() {
                "dynamic_agent_client" => ISSUED.to_owned(),
                known => known.to_owned(),
            };
            let client = says
                .client
                .as_ref()
                .map(|id| format!("&client_id={id}"))
                .unwrap_or_default();
            let to = format!(
                "Location: {}?code={CODE}&state={}{client}\r\n",
                param(body, "redirect_uri"),
                param(body, "state")
            );
            (302, to, String::new())
        }
        "/.well-known/openid-configuration" => (
            200,
            String::new(),
            json!({"jwks_uri": format!("{base}/keys"),
                   "revocation_endpoint": format!("{base}{REVOKE}")})
            .to_string(),
        ),
        "/keys" => (
            200,
            String::new(),
            keys().map(|k| k.to_string()).unwrap_or_default(),
        ),
        REVOKE => (200, String::new(), String::new()),
        TOKEN => {
            let (status, reply) = tokens(base, asked, says, body);
            (status, String::new(), reply)
        }
        _ => (404, String::new(), "{}".into()),
    }
}

/// One request, whole.
fn read(socket: &mut std::net::TcpStream) -> String {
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
    String::from_utf8_lossy(&raw).into_owned()
}

pub fn start() -> Result<Issuer, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let base = format!("http://127.0.0.1:{port}");
    let issuer = Issuer {
        base: base.clone(),
        seen: Arc::default(),
        says: Arc::new(Mutex::new(Says {
            subject: "user-1".into(),
            scope: format!("openid email offline_access resource.invoke {PLAN}"),
            nonce: None,
            refuse: None,
            client: Some(ISSUED.into()),
            slow: std::time::Duration::ZERO,
        })),
        stop: Arc::default(),
    };
    let (log, says, halt) = (
        issuer.seen.clone(),
        issuer.says.clone(),
        issuer.stop.clone(),
    );
    std::thread::spawn(move || {
        let mut asked = Asked::default();
        while !halt.load(Ordering::Relaxed) {
            let Ok((mut socket, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            let _ = socket.set_nonblocking(false);
            let text = read(&mut socket);
            let target = text.split(' ').nth(1).unwrap_or("").to_owned();
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            let body = match text.split_once("\r\n\r\n") {
                Some((_, body)) if !body.is_empty() => body,
                _ => query,
            };
            if let Ok(mut log) = log.lock() {
                log.push((path.to_owned(), body.to_owned()));
            }
            let Ok(now) = says.lock().map(|s| s.clone()) else {
                return;
            };
            let (status, extra, reply) = answer(&base, (path, body), &mut asked, &now);
            let head = format!(
                "HTTP/1.1 {status} X\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(reply.as_bytes());
        }
    });
    Ok(issuer)
}
