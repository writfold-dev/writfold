//! HTTPS to the provider: one blocking request on a worker thread, whose
//! bytes the caller polls, so an interrupt or a deadline is noticed within
//! [`POLL`] however the network behaves. The key is held in [`Secret`],
//! which prints as nothing, and every message that leaves this module is
//! scrubbed of it. Retries are decided by [`super::retry`] and only
//! before a response byte arrived.
use super::{
    limits,
    retry::{self, Failure},
};
use crate::providers::key::{self, Held};
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// How often a waiting request looks at the interrupt and the clock.
const POLL: Duration = Duration::from_millis(50);

/// The bounds of one request: idle on the wire (no byte) before it is
/// given up, the most a whole response may take, and the most bytes of it
/// that are kept. Tests give shorter ones; nothing else changes them.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub idle: Duration,
    pub total: Duration,
    pub cap: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            idle: Duration::from_secs(120),
            total: Duration::from_secs(900),
            cap: 32 << 20,
        }
    }
}

/// The API key. It has no `Debug` text and no `Display`.
#[derive(Clone)]
pub struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Secret(..)")
    }
}

impl Secret {
    /// A key that can be an `Authorization` value: visible ASCII only. The
    /// error never repeats it.
    pub fn new(key: String) -> Result<Self, String> {
        let fit = !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_graphic());
        if fit {
            Ok(Secret(key))
        } else {
            Err("the API key is empty or has characters a key cannot have".into())
        }
    }

    /// The key's text, for the two places that must have it: the
    /// `Authorization` header and the credential file (`auth`).
    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }

    /// Text with exactly the key taken out, nothing else changed.
    pub fn hide(&self, text: &str) -> String {
        text.replace(&self.0, "[key]")
    }

    /// Text with the key, and anything shaped like one, taken out.
    pub fn scrub(&self, text: &str) -> String {
        let text = text.replace(&self.0, "[key]");
        text.split(' ')
            .map(|word| match writfold_kb::report::secret_shaped(word) {
                true => "[key]",
                false => word,
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Where and how to ask.
#[derive(Clone, Debug)]
pub struct Endpoint {
    /// Without a trailing slash: `https://api.openai.com/v1`.
    pub base: String,
    pub key: Held,
    pub limits: Limits,
}

/// A response's bytes, and how they ended.
#[derive(Debug)]
pub struct Got {
    pub body: Vec<u8>,
    /// Why the body stops short of the connection's clean end, if it does.
    pub cut: Option<String>,
    /// The headers that state limits ([`limits::KEPT`]), names lower case.
    pub head: limits::Head,
}

/// Why there is no response, with the headers that stated limits when the
/// provider refused the request: a reached limit is when they matter.
#[derive(Debug)]
pub struct Lost {
    pub why: String,
    pub head: limits::Head,
    /// Mapped failure class for `native::picture::after` (#1577).
    pub fault: writfold_core::native::picture::Fault,
    /// Provider HTTP status code when the failure was an HTTP status.
    pub status: Option<u16>,
}

/// Map a Responses HTTP status code to `native::picture::Fault` (#1577).
pub fn status_fault(code: u16) -> writfold_core::native::picture::Fault {
    use writfold_core::native::picture::Fault;
    match code {
        401 | 403 | 429 => Fault::Unjudged,
        400 | 413 | 415 | 422 => Fault::Refused,
        _ => Fault::Other,
    }
}

impl From<String> for Lost {
    fn from(why: String) -> Self {
        let fault = if why == "interrupted" {
            writfold_core::native::picture::Fault::Stopped
        } else {
            writfold_core::native::picture::Fault::Other
        };
        Lost {
            why,
            head: Vec::new(),
            fault,
            status: None,
        }
    }
}

enum Msg {
    Head(limits::Head),
    Bytes(Vec<u8>),
    End,
    Cut(String),
    Failed(
        Failure,
        String,
        writfold_core::native::picture::Fault,
        Option<u16>,
    ),
}

impl Endpoint {
    /// A test's endpoint: the key is for the base's own origin.
    #[cfg(test)]
    pub fn new(base: String, key: Secret) -> Self {
        let key = Held::at(key, &[&base]);
        Endpoint::with(base, key)
    }

    pub fn with(base: String, key: Held) -> Self {
        Endpoint {
            base,
            key,
            limits: Limits::default(),
        }
    }

    /// A key is sent over TLS, or to this machine, and nowhere else:
    /// [`Held::authorize`] holds the same for every request.
    pub fn check(&self) -> Result<(), String> {
        match key::private(&self.base) {
            true => Ok(()),
            false => Err(key::UNSAFE.into()),
        }
    }

    /// The models the signed-in account offers. A question of its own, asked
    /// only after a request failed over its model.
    pub fn catalog(&self) -> Result<serde_json::Value, String> {
        self.check()?;
        let scrubbed = |why: String| self.key.secret().scrub(&why);
        let request = ureq::AgentBuilder::new()
            .user_agent(crate::AGENT)
            .timeout(Duration::from_secs(10))
            .redirects(0)
            .build()
            .get(&format!("{}/models", self.base));
        let reply = (self.key.authorize(request)?)
            .call()
            .map_err(|e| scrubbed(e.to_string()))?;
        let mut text = String::new();
        (reply.into_reader().take(4 << 20))
            .read_to_string(&mut text)
            .map_err(|e| scrubbed(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| format!("the answer is not JSON: {e}"))
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed channel means the receiver has gone, and a body that cannot be read is reported by what was read"
    )]
    fn send(&self, body: &str, tx: &mpsc::Sender<Msg>, cancel: &AtomicBool) {
        let agent = ureq::AgentBuilder::new()
            .user_agent(crate::AGENT)
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(self.limits.idle)
            .timeout_write(Duration::from_secs(120))
            .redirects(0)
            .build();
        let url = format!("{}/responses", self.base);
        let request = match self.key.authorize(agent.post(&url)) {
            Ok(request) => request,
            Err(why) => {
                let _ = tx.send(Msg::Failed(
                    Failure::Other,
                    why,
                    writfold_core::native::picture::Fault::Unsent,
                    None,
                ));
                return;
            }
        };
        let request = request
            .set("Content-Type", "application/json")
            .set("Accept", "text/event-stream");
        // The flight may have been withdrawn while this sender was queued.
        if let Err(why) = check_cancel(cancel) {
            return drop(tx.send(Msg::Failed(
                Failure::Other,
                why,
                writfold_core::native::picture::Fault::Stopped,
                None,
            )));
        }
        let response = match request.send_string(body) {
            Ok(response) if response.status() == 200 => response,
            other => return report_http_failure(other, tx),
        };
        stream_response(response, tx);
    }

    /// Send `body`; wait for the whole response, noticing `cancel`.
    #[cfg(test)]
    pub fn post(&self, body: &str, cancel: &Arc<AtomicBool>) -> Result<Got, Lost> {
        self.post_tapped(body, cancel, &mut |_| {})
    }

    /// As [`Endpoint::post`], and `tap` sees each chunk of the response as
    /// it arrives, before the whole is known. A retry happens only before
    /// the first byte, so the tap never sees a response twice.
    pub fn post_tapped(
        &self,
        body: &str,
        cancel: &Arc<AtomicBool>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        self.check()?;
        attempts(cancel, || {
            let (tx, rx) = mpsc::channel();
            let (me, text, flag) = (self.clone(), body.to_owned(), cancel.clone());
            writfold_runtime::threads::spawn_named("transport", move || me.send(&text, &tx, &flag));
            self.collect(&rx, cancel, tap)
        })
    }

    /// The bytes of one attempt. `Ok(Err(..))` is a failure before any
    /// byte; a failure after bytes ended up in `cut`.
    fn collect(
        &self,
        rx: &mpsc::Receiver<Msg>,
        cancel: &AtomicBool,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Attempt {
        let (begun, mut last) = (Instant::now(), Instant::now());
        let mut got = Got {
            body: Vec::new(),
            cut: None,
            head: Vec::new(),
        };
        loop {
            check_cancel(cancel)?;
            if begun.elapsed() > self.limits.total || last.elapsed() > self.limits.idle {
                return Err("the provider took too long".into());
            }
            match rx.recv_timeout(POLL) {
                Ok(Msg::Head(head)) => got.head = head,
                Ok(Msg::Bytes(bytes)) => {
                    last = Instant::now();
                    tap(&bytes);
                    got.body.extend_from_slice(&bytes);
                    if got.body.len() > self.limits.cap {
                        return Err("the response is too large".into());
                    }
                }
                Ok(Msg::End) => return Ok(Ok(got)),
                Ok(Msg::Cut(why)) => {
                    got.cut = Some(why);
                    return Ok(Ok(got));
                }
                Ok(Msg::Failed(how, why, fault, status)) => {
                    // After a byte, a failure is final whatever it is.
                    if !got.body.is_empty() {
                        return Err(self.key.secret().scrub(&why));
                    }
                    let lost = Lost {
                        why: self.key.secret().scrub(&why),
                        head: std::mem::take(&mut got.head),
                        fault,
                        status,
                    };
                    return Ok(Err((how, lost)));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    got.cut = Some("the connection was lost".into());
                    return Ok(Ok(got));
                }
            }
        }
    }
}

/// The headers of a response that state limits, and no other.
fn kept(response: &ureq::Response) -> limits::Head {
    (response.headers_names().iter())
        .map(|name| name.to_ascii_lowercase())
        .filter(|name| name.starts_with(limits::KEPT))
        .filter_map(|name| Some((name.clone(), response.header(&name)?.to_owned())))
        .collect()
}

pub(super) fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("interrupted".into());
    }
    Ok(())
}

type Attempt = Result<Result<Got, (Failure, Lost)>, String>;

fn attempts(cancel: &AtomicBool, mut send: impl FnMut() -> Attempt) -> Result<Got, Lost> {
    let mut made = 0u8;
    loop {
        check_cancel(cancel)?;
        made += 1;
        match send()? {
            Ok(got) => return Ok(got),
            Err((how, lost)) => {
                let Some(wait) = retry::admit(made, how, false) else {
                    return Err(lost);
                };
                nap(wait, cancel)?;
            }
        }
    }
}

fn nap(wait: Duration, cancel: &AtomicBool) -> Result<(), String> {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        check_cancel(cancel)?;
        std::thread::sleep(POLL);
    }
    Ok(())
}

fn report_http_failure(res: Result<ureq::Response, ureq::Error>, tx: &mpsc::Sender<Msg>) {
    match res {
        Ok(response) => {
            let code = response.status();
            let why = match code {
                300..400 => format!("status {code}: a redirect, which is not followed"),
                _ => format!("status {code}"),
            };
            let _ = tx.send(Msg::Failed(
                failure(code, "", None),
                why,
                status_fault(code),
                Some(code),
            ));
        }
        Err(ureq::Error::Status(code, response)) => {
            let wait = response.header("retry-after").and_then(|s| s.parse().ok());
            let _ = tx.send(Msg::Head(kept(&response)));
            let mut text = String::new();
            let _ = response.into_reader().take(4096).read_to_string(&mut text);
            let _ = tx.send(Msg::Failed(
                failure(code, &text, wait),
                summary(code, &text),
                status_fault(code),
                Some(code),
            ));
        }
        Err(ureq::Error::Transport(why)) => {
            let kind = why.kind();
            let before = matches!(
                kind,
                ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed
            );
            let (how, fault) = if before {
                (
                    Failure::Connect,
                    writfold_core::native::picture::Fault::Unsent,
                )
            } else {
                (Failure::Other, writfold_core::native::picture::Fault::Other)
            };
            let _ = tx.send(Msg::Failed(
                how,
                format!("the request failed ({kind:?})"),
                fault,
                None,
            ));
        }
    }
}

fn stream_response(response: ureq::Response, tx: &mpsc::Sender<Msg>) {
    let _ = tx.send(Msg::Head(kept(&response)));
    let mut reader = response.into_reader();
    let mut chunk = vec![0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => return drop(tx.send(Msg::End)),
            Ok(n) => {
                if tx.send(Msg::Bytes(chunk[..n].to_vec())).is_err() {
                    return;
                }
            }
            Err(why) => {
                return drop(tx.send(Msg::Cut(format!("the stream broke ({:?})", why.kind()))));
            }
        }
    }
}

fn failure(code: u16, body: &str, wait: Option<u64>) -> Failure {
    let quota = body.contains("insufficient_quota") || super::plan::spent(body);
    Failure::Status { code, quota, wait }
}

/// What the provider said was wrong, in one short line.
fn summary(code: u16, body: &str) -> String {
    let body = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
    let code_said = body["error"]["code"].as_str().unwrap_or("");
    let words = body["error"]["message"].as_str();
    if let Some(advice) = super::plan::told(code_said, words) {
        return advice;
    }
    let said = body["error"]["message"]
        .as_str()
        .or(body["detail"].as_str())
        .map(str::to_owned);
    let said: String = said.unwrap_or_default().chars().take(200).collect();
    format!("the provider answered {code}: {said}")
}
