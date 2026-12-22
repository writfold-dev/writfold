//! The loopback server of the browser flow: it binds `127.0.0.1` only,
//! serves `/auth/callback` until one request carries the `state` it issued,
//! and stops: on that request, on a timeout, or when asked. A request with
//! another state, another path or no code is answered and does not end it.
//! It also serves one short address that leads to the issuer's, which is too
//! long to click or copy out of a terminal.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The port the issuer's client is registered for, and its fallback.
pub const PORT: u16 = 1455;
const FALLBACK: u16 = 1457;

/// Why the wait ended without a code.
#[derive(Debug, Eq, PartialEq)]
pub enum Ended {
    Denied(String),
    Timeout,
    Cancelled,
    /// What was pasted instead is not from this sign-in.
    Bad(String),
}

/// What the issuer sent back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Answer {
    pub code: String,
    /// The client ID a first registration was given.
    pub client: Option<String>,
}

pub struct Callback {
    listener: TcpListener,
    /// The short path served, and where it leads.
    offer: Option<(String, String)>,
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
            .map_err(|why| format!("cannot listen on this machine for the sign-in: {why}"))?;
        Ok(Callback {
            listener,
            offer: None,
        })
    }

    pub fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |addr| addr.port())
    }

    pub fn redirect(&self) -> String {
        format!("http://127.0.0.1:{}/auth/callback", self.port())
    }

    /// Serve a short address that leads to `url`, and say it.
    pub fn offer(&mut self, url: &str) -> Result<String, String> {
        let path = format!("/{}", super::oauth::word(6)?);
        let link = format!("http://127.0.0.1:{}{path}", self.port());
        self.offer = Some((path, url.to_owned()));
        Ok(link)
    }

    /// Wait for the answer that carries `state` from `issuer`: from the
    /// browser, or pasted by the operator (the address it ended on).
    pub fn wait(
        &self,
        wanted: (&str, &str),
        timeout: Duration,
        (cancel, paste): (&AtomicBool, &mut dyn FnMut() -> Option<String>),
    ) -> Result<Answer, Ended> {
        let end = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Ended::Cancelled);
            }
            if Instant::now() >= end {
                return Err(Ended::Timeout);
            }
            if let Some(text) = paste() {
                return pasted(&text, wanted).map_err(Ended::Bad);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(done) = serve(stream, wanted, self.offer.as_ref()) {
                        return done;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }
}

/// Answer one connection; `Some` when it ends the wait.
fn serve(
    mut stream: TcpStream,
    wanted: (&str, &str),
    offer: Option<&(String, String)>,
) -> Option<Result<Answer, Ended>> {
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
    if let Some((_, url)) = offer.filter(|(short, _)| short == path) {
        send(
            &mut stream,
            "302 Found",
            &format!("Location: {url}\r\n"),
            "",
        );
        return None;
    }
    if path != "/auth/callback" {
        reply(&mut stream, "404 Not Found", "not found");
        return None;
    }
    match answer(query, wanted) {
        Reading::Other(why) => {
            reply(&mut stream, "400 Bad Request", why);
            None
        }
        Reading::Denied(why) => {
            reply(
                &mut stream,
                "200 OK",
                &page(
                    "Not signed in",
                    "The sign-in was refused. You can close this tab, and try again with /login.",
                ),
            );
            Some(Err(Ended::Denied(why)))
        }
        Reading::Good(answer) => {
            reply(
                &mut stream,
                "200 OK",
                &page(
                    "Back to your terminal",
                    "Your account said yes. Writfold finishes the sign-in there. You can close this tab.",
                ),
            );
            Some(Ok(answer))
        }
    }
}

/// What a query string says.
enum Reading {
    Good(Answer),
    /// The issuer's error code.
    Denied(String),
    /// Not an answer to this sign-in.
    Other(&'static str),
}

/// Read the issuer's answer. The state is checked before anything else in
/// it, then who sent it when it says (RFC 9207).
fn answer(query: &str, (state, issuer): (&str, &str)) -> Reading {
    let param = |name: &str| {
        query
            .split(['&', '#'])
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| unescape(value))
            .filter(|value| !value.is_empty())
    };
    if param("state").as_deref() != Some(state) {
        return Reading::Other("the state does not match this sign-in");
    }
    let from = param("iss");
    if from.is_some_and(|iss| iss.trim_end_matches('/') != issuer.trim_end_matches('/')) {
        return Reading::Other("the answer is from another issuer");
    }
    if let Some(error) = param("error") {
        return Reading::Denied(
            error
                .chars()
                .filter(|c| c.is_ascii_lowercase() || *c == '_')
                .take(40)
                .collect(),
        );
    }
    match param("code") {
        Some(code) => Reading::Good(Answer {
            code,
            client: param("client_id"),
        }),
        None => Reading::Other("the answer has no code"),
    }
}

/// The page the browser ends on, in the design's palette
/// (`docs/design/palette.md`): no script, and nothing fetched.
fn page(title: &str, words: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>Writfold</title>\
         <style>html{{background:#1A1917;color:#E8E4DA;font:17px/1.6 ui-monospace,Menlo,\
         Consolas,monospace}}body{{max-width:34em;margin:22vh auto;padding:0 1.5em}}\
         b{{color:#D97757}}h1{{font-size:1.35em;color:#FAF8F2;margin:.8em 0 .3em}}\
         p{{color:#B8B3A8;margin:0}}</style><b>❯ writfold</b><h1>{title}</h1><p>{words}</p>"
    )
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) {
    send(stream, status, "", body);
}

fn send(stream: &mut TcpStream, status: &str, extra: &str, body: &str) {
    let text = format!(
        "HTTP/1.1 {status}\r\n{extra}Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

/// What an operator pasted instead of waiting: the address the browser
/// ended on.
pub fn pasted(text: &str, wanted: (&str, &str)) -> Result<Answer, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("nothing was pasted".into());
    }
    let Some((_, query)) = text.split_once('?') else {
        return Err("paste the whole address the browser ends on".into());
    };
    match answer(query, wanted) {
        Reading::Good(answer) => Ok(answer),
        Reading::Denied(why) => Err(format!("sign-in was denied ({why})")),
        Reading::Other(why) => Err(format!("the pasted address is not usable: {why}")),
    }
}
