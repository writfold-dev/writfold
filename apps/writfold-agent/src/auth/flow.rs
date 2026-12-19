//! The two ChatGPT sign-in flows and refresh: from a code (or a device
//! code) to a stored-shape [`Credential`]. Everything slow reports what it
//! is doing through [`Progress`] and stops when `cancel` is set.
use super::callback::{Callback, Ended};
use super::credential::Credential;
use super::oauth::{self, Config, Pkce, Tokens};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What the operator is told while a flow waits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Progress {
    /// Go to this address; `opened` says a browser was started for it.
    Url { url: String, opened: bool },
    /// Go to this address and type this code.
    Code { url: String, code: String },
}

/// How a sign-in ended without a credential.
#[derive(Debug, Eq, PartialEq)]
pub enum Failed {
    Denied(String),
    Timeout,
    Cancelled,
    Other(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::Denied(why) => write!(out, "sign-in was denied ({why})"),
            Failed::Timeout => out.write_str("sign-in timed out"),
            Failed::Cancelled => out.write_str("sign-in was cancelled"),
            Failed::Other(why) => out.write_str(why),
        }
    }
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Failed::Other(why)
    }
}

impl From<Ended> for Failed {
    fn from(ended: Ended) -> Self {
        match ended {
            Ended::Denied(why) => Failed::Denied(why),
            Ended::Timeout => Failed::Timeout,
            Ended::Cancelled => Failed::Cancelled,
            Ended::Bad(why) => Failed::Other(why),
        }
    }
}

/// The caller's side of a flow.
pub struct Hooks<'a> {
    pub say: &'a mut dyn FnMut(Progress),
    pub cancel: &'a AtomicBool,
    /// Start a browser at an address; whether one was started.
    pub open: &'a dyn Fn(&str) -> bool,
    pub timeout: Duration,
    /// The port to listen on: `callback::PORT`, or 0 in tests.
    pub port: u16,
    /// Seconds between polls of the device flow, when the issuer names none.
    pub poll: Duration,
    /// What the operator pasted instead of using the browser, if anything.
    pub paste: &'a mut dyn FnMut() -> Option<String>,
    pub now: u64,
}

/// A credential from tokens: mint the key and read who it is.
pub fn complete(config: &Config, got: Tokens, now: u64) -> Result<Credential, String> {
    let key = config.mint_key(got.id_token.reveal())?;
    let (expires_at, account) = oauth::identity(&got.id_token, now);
    Ok(Credential::Chatgpt {
        key,
        refresh: got.refresh,
        id_token: got.id_token,
        expires_at,
        account,
    })
}

/// Renew a ChatGPT credential with its refresh token.
pub fn refresh(config: &Config, old: &Credential, now: u64) -> Result<Credential, String> {
    let Credential::Chatgpt { refresh, .. } = old else {
        return Err("only a ChatGPT sign-in can be renewed".into());
    };
    let token = refresh
        .as_ref()
        .ok_or("this sign-in has no refresh token; sign in again")?;
    let mut got = config.refresh(token.reveal())?;
    if got.refresh.is_none() {
        got.refresh = Some(token.clone());
    }
    complete(config, got, now)
}

/// The browser flow: listen, show the address, wait for the code with the
/// issued state, exchange it.
pub fn browser(config: &Config, hooks: &mut Hooks<'_>) -> Result<Credential, Failed> {
    let listener = Callback::bind(hooks.port)?;
    let (pkce, state) = (Pkce::new()?, oauth::state()?);
    let redirect = listener.redirect();
    let url = config.authorize_url(&redirect, &pkce, &state);
    let opened = (hooks.open)(&url);
    (hooks.say)(Progress::Url { url, opened });
    let code = listener.wait(&state, hooks.timeout, (hooks.cancel, &mut *hooks.paste))?;
    let got = config.exchange_code(&code, &redirect, &pkce.verifier)?;
    Ok(complete(config, got, hooks.now)?)
}

/// The device flow for a host with no browser to open or reach.
pub fn device(config: &Config, hooks: &mut Hooks<'_>) -> Result<Credential, Failed> {
    let body = serde_json::json!({"client_id": config.client_id});
    let (status, asked) = config.post_json("/api/accounts/deviceauth/usercode", &body)?;
    if status == 404 {
        return Err(Failed::Other(
            "the issuer does not offer device sign-in".into(),
        ));
    }
    let text = |name: &str| {
        asked
            .get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let (Some(id), Some(code)) = (
        text("device_auth_id"),
        text("user_code").or_else(|| text("usercode")),
    ) else {
        return Err(Failed::Other("the issuer gave no device code".into()));
    };
    let wait = text("interval")
        .and_then(|n| n.trim().parse().ok())
        .map_or(hooks.poll, Duration::from_secs);
    let url = format!("{}/codex/device", config.issuer.trim_end_matches('/'));
    (hooks.say)(Progress::Code {
        url,
        code: code.clone(),
    });
    let end = Instant::now() + hooks.timeout;
    let polled = serde_json::json!({"device_auth_id": id, "user_code": code});
    let done = loop {
        if hooks.cancel.load(Ordering::Relaxed) {
            return Err(Failed::Cancelled);
        }
        if Instant::now() >= end {
            return Err(Failed::Timeout);
        }
        let (status, body) = config.post_json("/api/accounts/deviceauth/token", &polled)?;
        match status {
            200 => break body,
            403 | 404 => std::thread::sleep(wait),
            other => return Err(Failed::Other(format!("device sign-in failed ({other})"))),
        }
    };
    let text = |name: &str| {
        done.get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let (Some(code), Some(verifier)) = (text("authorization_code"), text("code_verifier")) else {
        return Err(Failed::Other(
            "the issuer's device answer was incomplete".into(),
        ));
    };
    let redirect = format!(
        "{}/deviceauth/callback",
        config.issuer.trim_end_matches('/')
    );
    let got = config.exchange_code(&code, &redirect, &verifier)?;
    Ok(complete(config, got, hooks.now)?)
}
