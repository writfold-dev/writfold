//! The browser sign-in and refresh: from a click in ChatGPT to a stored
//! [`Credential`]. It reports what it is doing through [`Progress`] and
//! stops when `cancel` is set.
use super::callback::{Answer, Callback, Ended};
use super::credential::{Client, Credential};
use super::oauth::{self, Attempt, Config, Refused};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// What the operator is told while a flow waits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Progress {
    /// Go to `link` (on this machine, it leads to `url`); `opened` says a
    /// browser was started for it.
    Url {
        link: String,
        url: String,
        opened: bool,
    },
}

/// How a sign-in ended without a credential.
#[derive(Debug, Eq, PartialEq)]
pub enum Failed {
    Denied(String),
    /// Signed in, but the operator did not allow the plan to be used; the
    /// registration is kept so the next try asks for it again.
    NoPlan(Client),
    Timeout,
    Cancelled,
    Other(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::Denied(why) => write!(out, "sign-in was denied ({why})"),
            Failed::NoPlan(_) => out.write_str(
                "signed in, but Writfold was not allowed to use your ChatGPT plan; /login again to allow it, or use an API key",
            ),
            Failed::Timeout => out.write_str(
                "sign-in timed out; if the browser showed an error, run `writfold-agent logout --forget` and try again",
            ),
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

impl From<Refused> for Failed {
    fn from(why: Refused) -> Self {
        Failed::Other(why.said)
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

/// What this installation already is to the issuer.
#[derive(Clone, Debug)]
pub struct Known {
    pub host: String,
    pub client: Option<Client>,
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
    /// What the operator pasted instead of using the browser, if anything.
    pub paste: &'a mut dyn FnMut() -> Option<String>,
    pub now: u64,
}

/// The client this answer is for: the one asked for, or the one just
/// issued. An answer that names another one is refused.
fn client_of(answer: &Answer, attempt: &Attempt) -> Result<String, String> {
    match (&attempt.client, &answer.client) {
        (Some(known), Some(other)) if known != other => {
            Err("the answer is for another registration; nothing was saved".into())
        }
        (Some(known), _) => Ok(known.clone()),
        (None, Some(issued)) => Ok(issued.clone()),
        (None, None) => Err(
            "the answer has no client ID, so this installation is not registered; paste the whole address the browser ends on"
                .into(),
        ),
    }
}

/// The browser flow: listen, show the address, wait for the answer to this
/// attempt, exchange its code, and check who signed in and what they allowed.
pub fn browser(
    config: &Config,
    known: &Known,
    hooks: &mut Hooks<'_>,
) -> Result<Credential, Failed> {
    config.check()?;
    let mut listener = Callback::bind(hooks.port)?;
    let held = known.client.as_ref();
    let attempt = Attempt::new(
        listener.redirect(),
        known.host.clone(),
        (
            held.map(|client| client.id.clone()),
            held.is_some_and(|client| !client.plan),
        ),
    )?;
    let url = config.authorize_url(&attempt);
    let link = listener.offer(&url)?;
    let opened = (hooks.open)(&url);
    (hooks.say)(Progress::Url { link, url, opened });
    let answer = listener.wait(
        (&attempt.state, &config.issuer),
        hooks.timeout,
        (hooks.cancel, &mut *hooks.paste),
    )?;
    let id = client_of(&answer, &attempt)?;
    let got = config.exchange_code(&answer.code, &id, &attempt)?;
    let token = got
        .id_token
        .as_ref()
        .ok_or_else(|| "the issuer gave no id token".to_owned())?;
    let who = oauth::identity(config, token, (&id, &attempt.nonce, hooks.now))?;
    if let Some(client) = held.filter(|client| client.subject != who.subject) {
        return Err(Failed::Other(format!(
            "that is another ChatGPT account; this installation is registered for {}. To change accounts, run `writfold-agent logout --forget`, then sign in",
            client.label.as_deref().unwrap_or("the first one")
        )));
    }
    let client = Client {
        id,
        subject: who.subject,
        label: who.label,
        plan: got.scopes.iter().any(|scope| scope == oauth::PLAN),
    };
    if !client.plan {
        return Err(Failed::NoPlan(client));
    }
    Ok(Credential::Chatgpt {
        access: got.access,
        refresh: got.refresh,
        expires_at: hooks.now.saturating_add(got.lasts),
        client,
    })
}

/// Renew a ChatGPT credential with its refresh token, which the issuer
/// replaces: the answer is to be stored before it is used.
pub fn refresh(config: &Config, old: &Credential, now: u64) -> Result<Credential, Refused> {
    let refused = |said: &str| Refused {
        code: None,
        said: said.to_owned(),
    };
    let Credential::Chatgpt {
        refresh, client, ..
    } = old
    else {
        return Err(refused("only a ChatGPT sign-in can be renewed"));
    };
    let token = refresh
        .as_ref()
        .ok_or_else(|| refused("this sign-in has no refresh token"))?;
    let got = config.refresh(token.reveal(), &client.id)?;
    Ok(Credential::Chatgpt {
        access: got.access,
        refresh: got.refresh.or_else(|| refresh.clone()),
        expires_at: now.saturating_add(got.lasts),
        client: client.clone(),
    })
}
