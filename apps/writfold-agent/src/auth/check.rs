//! The one request that proves a sign-in (#1120): the provider's list of
//! models, which spends nothing. It is put on through [`Held::authorize`]
//! like any request, and nothing of the session goes with it.
use crate::providers::key::Held;
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

/// How long a provider has to answer.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// What the provider said of a sign-in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Checked {
    /// It works, and these are its models.
    Models(Vec<String>),
    /// 401 (but for the row's `scope_codes`): the key is not taken. Nothing is to be stored.
    Refused(u16),
    /// The key would not be sent to that address: why. Nothing is stored.
    Unsent(String),
    /// 403, or a 401 with a code of the row's: what the provider said. A key may be allowed to make responses
    /// and not to list models, so the operator says whether to keep it.
    Forbidden { code: u16, said: String },
    /// No answer, or one that says nothing of the key: why.
    Silent(String),
}

/// Ask `base` for its models with `held`. `scope_codes` are the error codes
/// under which a 401 is about a permission.
pub fn check(held: &Held, base: &str, patience: Duration, scope_codes: &[&str]) -> Checked {
    let agent = ureq::AgentBuilder::new()
        .user_agent(crate::AGENT)
        .timeout(patience)
        .redirects(0)
        .build();
    let request = agent.get(&format!("{}/models", base.trim_end_matches('/')));
    let request = match held.authorize(request) {
        Ok(request) => request,
        Err(why) => return Checked::Unsent(why),
    };
    match request.call() {
        Ok(reply) if reply.status() == 200 => listed(reply),
        Ok(reply) => Checked::Silent(format!("status {}", reply.status())),
        Err(ureq::Error::Status(code @ (401 | 403), reply)) => {
            let error = error(reply);
            let text = |name: &str| error.get(name).and_then(Value::as_str);
            let scope = text("code").is_some_and(|code| scope_codes.contains(&code));
            if code == 401 && !scope {
                return Checked::Refused(code);
            }
            let said = text("message").unwrap_or("no reason given");
            Checked::Forbidden {
                code,
                said: shown(said, held.secret().reveal()),
            }
        }
        Err(ureq::Error::Status(code, _)) => Checked::Silent(format!("status {code}")),
        Err(ureq::Error::Transport(_)) => Checked::Silent("no answer".to_owned()),
    }
}

/// The most of a provider's words that are shown.
const SAID: usize = 200;

/// What a refusal says of itself: its `error`, or nothing.
fn error(reply: ureq::Response) -> Value {
    let mut text = String::new();
    let read = reply.into_reader().take(16 << 10).read_to_string(&mut text);
    let body = read
        .ok()
        .and_then(|_| serde_json::from_str::<Value>(&text).ok());
    body.and_then(|mut body| body.get_mut("error").map(Value::take))
        .unwrap_or(Value::Null)
}

/// A provider's words on one line, cut short, and never with the key in them.
fn shown(said: &str, secret: &str) -> String {
    let said = match secret.is_empty() {
        true => said.to_owned(),
        false => said.replace(secret, "…"),
    };
    let shown = said.chars().filter(|c| !c.is_control());
    shown.take(SAID).collect()
}

/// The ids of a list: a key's `data`, a plan's `models` that are listed.
fn listed(reply: ureq::Response) -> Checked {
    let mut text = String::new();
    if reply
        .into_reader()
        .take(4 << 20)
        .read_to_string(&mut text)
        .is_err()
    {
        return Checked::Silent("the answer could not be read".to_owned());
    }
    let Ok(body) = serde_json::from_str::<Value>(&text) else {
        return Checked::Silent("the answer is not a list of models".to_owned());
    };
    let rows = body.get("data").or_else(|| body.get("models"));
    let Some(rows) = rows.and_then(Value::as_array) else {
        return Checked::Silent("the answer is not a list of models".to_owned());
    };
    let shown = |row: &&Value| {
        row.get("visibility")
            .and_then(Value::as_str)
            .is_none_or(|how| how == "list")
    };
    let id = |row: &Value| {
        let id = row.get("id").or_else(|| row.get("slug"))?.as_str()?;
        Some(id.to_owned())
    };
    Checked::Models(rows.iter().filter(shown).filter_map(id).collect())
}

#[cfg(test)]
mod tests;
