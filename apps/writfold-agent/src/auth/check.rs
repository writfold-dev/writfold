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
    /// 401: the key is not taken. Nothing is to be stored.
    Refused(u16),
    /// The key would not be sent to that address: why. Nothing is stored.
    Unsent(String),
    /// 403: what the provider said. A key may be allowed to make responses
    /// and not to list models, so the operator says whether to keep it.
    Forbidden(String),
    /// No answer, or one that says nothing of the key: why.
    Silent(String),
}

/// Ask `base` for its models with `held`.
pub fn check(held: &Held, base: &str, patience: Duration) -> Checked {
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
        Err(ureq::Error::Status(401, _)) => Checked::Refused(401),
        Err(ureq::Error::Status(403, reply)) => {
            Checked::Forbidden(message(reply, held.secret().reveal()))
        }
        Err(ureq::Error::Status(code, _)) => Checked::Silent(format!("status {code}")),
        Err(ureq::Error::Transport(_)) => Checked::Silent("no answer".to_owned()),
    }
}

/// The most of a provider's words that are shown.
const SAID: usize = 200;

/// The message of a refusal: the provider's words on one line, cut short,
/// and never with the key in them.
fn message(reply: ureq::Response, secret: &str) -> String {
    let mut text = String::new();
    let read = reply.into_reader().take(16 << 10).read_to_string(&mut text);
    let body = read
        .ok()
        .and_then(|_| serde_json::from_str::<Value>(&text).ok());
    let said = (body.as_ref())
        .and_then(|body| body.get("error")?.get("message")?.as_str())
        .unwrap_or("no reason given");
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
