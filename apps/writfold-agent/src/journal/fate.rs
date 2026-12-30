//! Host-written journal line recording the final fate of a calling program's
//! inbox message (#1082, `docs/rfcs/2026-12-23-sitting-mail.md`).
use serde_json::{Value, json};
use writfold_harness::bus::MailFate;

/// Outcome recorded on a `fate` journal line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Delivered,
    Refused,
    Bounced,
    Lapsed,
    /// A malformed inbox line (over bound, non-UTF-8, unparseable) skipped and
    /// named (#1083 case 8).
    Skipped,
}

impl Outcome {
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Delivered => "delivered",
            Outcome::Refused => "refused",
            Outcome::Bounced => "bounced",
            Outcome::Lapsed => "lapsed",
            Outcome::Skipped => "skipped",
        }
    }

    pub fn from_word(word: &str) -> Result<Self, String> {
        match word {
            "delivered" => Ok(Outcome::Delivered),
            "refused" => Ok(Outcome::Refused),
            "bounced" => Ok(Outcome::Bounced),
            "lapsed" => Ok(Outcome::Lapsed),
            "skipped" => Ok(Outcome::Skipped),
            other => Err(format!("unknown fate {other:?}")),
        }
    }
}

impl From<MailFate> for Outcome {
    fn from(fate: MailFate) -> Self {
        match fate {
            MailFate::Delivered => Outcome::Delivered,
            MailFate::Refused => Outcome::Refused,
            MailFate::Bounced => Outcome::Bounced,
            MailFate::Lapsed => Outcome::Lapsed,
        }
    }
}

/// One `fate` journal line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fate {
    pub id: String,
    pub outcome: Outcome,
    pub reason: Option<String>,
}

pub fn encode(fate: &Fate) -> Value {
    let mut obj = json!({"id": fate.id, "fate": fate.outcome.word()});
    if let Some(reason) = &fate.reason
        && let Value::Object(map) = &mut obj
    {
        map.insert("reason".to_owned(), Value::String(reason.clone()));
    }
    json!({"fate": obj})
}

pub fn decode(value: &Value) -> Result<Fate, String> {
    let id = value["id"]
        .as_str()
        .ok_or("fate line without id")?
        .to_owned();
    let word = value["fate"].as_str().ok_or("fate line without fate")?;
    let outcome = Outcome::from_word(word)?;
    let reason = value["reason"].as_str().map(str::to_owned);
    Ok(Fate {
        id,
        outcome,
        reason,
    })
}
