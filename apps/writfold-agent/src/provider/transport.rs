//! HTTPS to the provider: async HTTP/1.1 + rustls on the shared Tokio runtime
//! (#1895), racing every socket operation against cooperative cancellation and
//! idle/total deadlines inside `tokio::select!`. The key is held in [`Secret`],
//! which prints as nothing, and every message that leaves this module is
//! scrubbed of it. Retries are decided by [`super::retry`] and only before a
//! response byte arrived.
use super::{
    limits,
    retry::{self, Failure},
};
use crate::providers::{
    Wire,
    key::{self, Held},
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Notify;

mod body;
mod wire;

#[cfg(test)]
mod tests;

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
    /// Wire protocol (`Responses` or `Chat`).
    pub wire: Wire,
    /// Whether reasoning output from this provider is sent back to it.
    pub keeps: bool,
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
            wire: Wire::Responses,
            keeps: true,
        }
    }

    /// Construct an endpoint for a specific wire protocol and reasoning-keep flag.
    pub fn with_wire(base: String, key: Held, wire: Wire, keeps: bool) -> Self {
        Endpoint {
            base,
            key,
            limits: Limits::default(),
            wire,
            keeps,
        }
    }

    /// A key is sent over TLS, or to this machine, and nowhere else:
    /// [`Held::authorize_header`] holds the same for every request.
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
        crate::runtime::block_on(wire::get_catalog(&self.base, &self.key))
            .ok_or_else(|| "the async runtime could not start".to_owned())?
    }

    /// Send `body`; wait for the whole response, noticing `cancel`.
    #[cfg(test)]
    pub fn post(&self, body: &str, cancel: &Arc<AtomicBool>) -> Result<Got, Lost> {
        self.post_tapped(body, cancel, &mut |_| {})
    }

    /// As [`Endpoint::post`], and `tap` sees each chunk of the response as
    /// it arrives, before the whole is known. A retry happens only before
    /// the first byte, so the tap never sees a response twice.
    #[cfg(test)]
    pub fn post_tapped(
        &self,
        body: &str,
        cancel: &Arc<AtomicBool>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        self.post_tapped_notified(body, cancel, None, tap)
    }

    /// Async-notified variant used by [`crate::provider::OpenAi`] so an `Esc`
    /// or stop aborts the in-flight TCP/TLS read immediately without polling.
    pub fn post_tapped_notified(
        &self,
        body: &str,
        cancel: &Arc<AtomicBool>,
        wake: Option<&Notify>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        self.check()?;
        let cancel = wire::Cancel { flag: cancel, wake };
        let Some(res) = crate::runtime::block_on(self.post_async(body, &cancel, tap)) else {
            return Err("the async runtime could not start".to_owned().into());
        };
        res
    }

    async fn post_async(
        &self,
        body: &str,
        cancel: &wire::Cancel<'_>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        let mut made = 0_u8;
        loop {
            cancel.check()?;
            made = made.saturating_add(1);
            match wire::post_once(
                (&self.base, self.wire, &self.key, self.limits),
                body,
                cancel,
                tap,
            )
            .await?
            {
                Ok(got) => return Ok(got),
                Err((how, lost)) => {
                    let Some(wait) = retry::admit(made, how, false) else {
                        return Err(lost);
                    };
                    nap_async(wait, cancel).await?;
                }
            }
        }
    }
}

pub(super) fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("interrupted".into());
    }
    Ok(())
}

pub(super) type Attempt = Result<Result<Got, (Failure, Lost)>, String>;

#[cfg(test)]
fn attempts(cancel: &AtomicBool, mut send: impl FnMut() -> Attempt) -> Result<Got, Lost> {
    let mut made = 0_u8;
    loop {
        check_cancel(cancel)?;
        made = made.saturating_add(1);
        match send()? {
            Ok(got) => return Ok(got),
            Err((how, lost)) => {
                let Some(wait) = retry::admit(made, how, false) else {
                    return Err(lost);
                };
                let token = wire::Cancel {
                    flag: cancel,
                    wake: None,
                };
                crate::runtime::block_on(nap_async(wait, &token))
                    .ok_or_else(|| "the async runtime could not start".to_owned())??;
            }
        }
    }
}

async fn nap_async(wait: Duration, cancel: &wire::Cancel<'_>) -> Result<(), String> {
    if wait.is_zero() {
        return cancel.check();
    }
    match crate::runtime::race(cancel.wait(), tokio::time::sleep(wait)).await {
        crate::runtime::Either::First(()) => Err("interrupted".to_owned()),
        crate::runtime::Either::Second(()) => cancel.check(),
    }
}

pub(super) fn failure_for(wire: Wire, code: u16, body: &str, wait: Option<u64>) -> Failure {
    let mut quota = body.contains("insufficient_quota") || super::plan::spent(body);
    if !quota && wire == Wire::Chat && code == 429 && chat_limit_words(body) {
        quota = true;
    }
    Failure::Status { code, quota, wait }
}

/// On Chat Completions (Kimi, Z.ai), a 429 carrying the provider's words about
/// a reached limit is not retried (#1121, #1122).
fn chat_limit_words(body: &str) -> bool {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    let text = parsed["error"]["message"]
        .as_str()
        .or_else(|| parsed["message"].as_str())
        .or_else(|| parsed["detail"].as_str())
        .unwrap_or("")
        .trim();
    !text.is_empty()
}

/// What the provider said was wrong, in one short line.
pub(super) fn summary(code: u16, body: &str) -> String {
    let body = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
    let code_said = body["error"]["code"].as_str().unwrap_or("");
    let words = body["error"]["message"].as_str();
    if let Some(advice) = super::plan::told(code_said, words) {
        return advice;
    }
    let said = body["error"]["message"]
        .as_str()
        .or(body["detail"].as_str())
        .or(body["message"].as_str())
        .map(str::to_owned);
    let said: String = said.unwrap_or_default().chars().take(200).collect();
    if code == 401 {
        let suffix = if said.is_empty() {
            String::new()
        } else {
            format!(": {said}")
        };
        return format!("sign-in failed (401){suffix} · check your key with /login");
    }
    format!("the provider answered {code}: {said}")
}
