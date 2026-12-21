//! The loopback server of the browser flow: it binds `127.0.0.1` only,
//! serves `/auth/callback` until one request carries the `state` it issued,
//! and stops: on that request, on a timeout, or when asked. A request with
//! another state, another path or no code is answered and does not end it.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The port the issuer's client is registered for, and its fallback.
pub const PORT: u16 = 1455;
const FALLBACK: u16 = 1457;
const PAGE: &str = "<!doctype html><title>Writfold</title><p>Signed in. You can close this tab and return to the terminal.";

/// Why the wait ended without a code.
#[derive(Debug, Eq, PartialEq)]
pub enum Ended {
    Denied(String),
    Timeout,
    Cancelled,
    /// What was pasted instead is not from this sign-in.
    Bad(String),
}

pub struct Callback {
    listener: TcpListener,
}

impl Callback {
    /// Bind `port` (0 for any); the registered port falls back once.
    pub fn bind(port: u16) -> Result<Self, String> {
        let bind = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let listener = match bind(port) {
            Err(why) if port == PORT && why.kind() == std::io::ErrorKind::AddrInUse => {
                bind(FALLBACK)
            }
            other => other,
        }
        .map_err(|why| {
            format!(
                "cannot listen on this machine for the sign-in: {}",
                why.kind()
            )
        })?;
        listener
            .set_nonblocking(true)
            .ok()
            .ok_or_else(|| "cannot listen on this machine for the sign-in".to_owned())?;
        Ok(Callback { listener })
    }

    pub fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |addr| addr.port())
    }

    pub fn redirect(&self) -> String {
        format!("http://127.0.0.1:{}/auth/callback", self.port())
    }

    /// Wait for the code that comes with `state`: from the browser, or
    /// pasted by the operator (the redirect address, or the bare code).
    pub fn wait(
        &self,
        state: &str,
        timeout: Duration,
        (cancel, paste): (&AtomicBool, &mut dyn FnMut() -> Option<String>),
    ) -> Result<String, Ended> {
        let end = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Ended::Cancelled);
            }
            if Instant::now() >= end {
                return Err(Ended::Timeout);
            }
            if let Some(text) = paste() {
                return pasted(&text, state).map_err(Ended::Bad);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(done) = serve(stream, state) {
                        return done;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }
}

/// Answer one connection; `Some` when it ends the wait.
fn serve(mut stream: TcpStream, state: &str) -> Option<Result<String, Ended>> {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a socket that refuses the option still serves; the read that follows reports its own failure"
    )]
    let _ = stream.set_nonblocking(false);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a socket that refuses the option still serves; the read that follows reports its own failure"
    )]
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut raw = [0u8; 4096];
    let mut len = 0;
    while len < raw.len() && !raw[..len].windows(2).any(|w| w == b"\r\n") {
        match stream.read(&mut raw[len..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => len += n,
        }
    }
    let head = String::from_utf8_lossy(&raw[..len]).into_owned();
    let target = head
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .split(' ')
        .next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/auth/callback" {
        reply(&mut stream, "404 Not Found", "not found");
        return None;
    }
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| unescape(value))
    };
    if param("state").as_deref() != Some(state) {
        reply(
            &mut stream,
            "400 Bad Request",
            "the state does not match this sign-in",
        );
        return None;
    }
    if let Some(error) = param("error") {
        reply(
            &mut stream,
            "200 OK",
            "Sign-in was denied. You can close this tab.",
        );
        return Some(Err(Ended::Denied(
            error
                .chars()
                .filter(|c| c.is_ascii_lowercase() || *c == '_')
                .take(40)
                .collect(),
        )));
    }
    let Some(code) = param("code").filter(|code| !code.is_empty()) else {
        reply(&mut stream, "400 Bad Request", "no code");
        return None;
    };
    reply(&mut stream, "200 OK", PAGE);
    Some(Ok(code))
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) {
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed or broken output cannot be told about, and the caller goes on"
    )]
    let _ = stream.write_all(text.as_bytes());
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let hex = |from: usize| {
            let pair = text.get(from..from + 2)?;
            u8::from_str_radix(pair, 16).ok()
        };
        match (*byte, hex(at + 1)) {
            (b'%', Some(value)) => {
                out.push(value);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (other, _) => {
                out.push(other);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What an operator pasted instead of waiting: the redirect URL, or the
/// bare code. The state must match when a URL is given.
pub fn pasted(text: &str, state: &str) -> Result<String, String> {
    let text = text.trim();
    let Some((_, query)) = text.split_once('?') else {
        return if text.is_empty() {
            Err("nothing was pasted".into())
        } else {
            Ok(text.to_owned())
        };
    };
    let find = |name: &str| {
        query
            .split(['&', '#'])
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| unescape(value))
    };
    if find("state").as_deref() != Some(state) {
        return Err("the pasted address is not from this sign-in (state differs)".into());
    }
    find("code").ok_or_else(|| "the pasted address has no code".to_owned())
}
