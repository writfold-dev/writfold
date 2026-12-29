//! Proposer act and settlement records for tracked proposals (#1780, RFC
//! `docs/rfcs/2026-12-26-many-writers-one-kb.md` section 5).
//!
//! All three files live in `.writfold/proposals/`:
//! - `<id>.json`: the call only (`writfold-proposal/1`)
//! - `<id>.by-<8hex>.json`: one proposing act (`writfold-proposal-act/1`)
//! - `<id>.settled-<8hex>.json`: one settlement (`writfold-proposal-settled/1`)
//!
//! Settling never removes tracked files; `settlement_counts` enforces Law W
//! (`writfold_core::author::counts` on `Act::Settle`) and same-session
//! refusal (`no_session_settles_nothing`).
use crate::author::Stamp;
use crate::error::{KbError, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use writfold_core::author::{Act, Author, Policy, author, counts};

pub const ACT_SCHEMA: &str = "writfold-proposal-act/1";
pub const SETTLED_SCHEMA: &str = "writfold-proposal-settled/1";
/// Hex digits used in `.by-<8hex>.json` and `.settled-<8hex>.json` names.
pub const SUFFIX_LEN: usize = 8;

/// One act of proposing a call (written once beside `<id>.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActRecord {
    pub id: String,
    pub author: Stamp,
    pub session: Option<String>,
    pub run: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: String,
}

impl ActRecord {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": ACT_SCHEMA,
            "id": self.id,
            "author": self.author.to_json(),
            "session": self.session,
            "run": self.run,
            "created": self.created,
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        (text("schema")? == ACT_SCHEMA).then_some(())?;
        let author = Stamp::from_json(value.get("author")?).ok()?;
        Some(Self {
            id: text("id")?,
            author,
            session: text("session"),
            run: text("run"),
            created: text("created")?,
        })
    }

    /// Eight-hex digest of this act's JSON for its `.by-<8hex>.json` filename.
    pub fn digest8(&self) -> String {
        digest8(&self.to_json())
    }
}

/// One settlement record (accepted or dropped; removes nothing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settlement {
    pub id: String,
    /// `"accepted"` or `"dropped"`.
    pub outcome: String,
    /// Relative KB path of the created record when `outcome == "accepted"`.
    pub record_path: Option<String>,
    pub author: Stamp,
    pub session: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: String,
}

impl Settlement {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SETTLED_SCHEMA,
            "id": self.id,
            "outcome": self.outcome,
            "record_path": self.record_path,
            "author": self.author.to_json(),
            "session": self.session,
            "created": self.created,
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        (text("schema")? == SETTLED_SCHEMA).then_some(())?;
        let outcome = text("outcome")?;
        if !matches!(outcome.as_str(), "accepted" | "dropped") {
            return None;
        }
        let author = Stamp::from_json(value.get("author")?).ok()?;
        Some(Self {
            id: text("id")?,
            outcome,
            record_path: text("record_path"),
            author,
            session: text("session"),
            created: text("created")?,
        })
    }

    /// Eight-hex digest for `.settled-<8hex>.json`.
    pub fn digest8(&self) -> String {
        digest8(&self.to_json())
    }
}

pub fn digest8(value: &Value) -> String {
    let material = value.to_string();
    let hex = crate::hex::hex(&Sha256::digest(material.as_bytes()));
    hex.get(..SUFFIX_LEN).unwrap_or(&hex).to_owned()
}

pub fn valid_suffix(s: &str) -> bool {
    s.len() == SUFFIX_LEN
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `session` is the sole proposer session of `acts` (dropping one's
/// own claim: `Act::DropOwn`, class `None`).
pub fn is_own_claim(acts: &[ActRecord], session: Option<&str>) -> bool {
    let Some(s) = session.filter(|s| !s.is_empty()) else {
        return false;
    };
    !acts.is_empty() && acts.iter().all(|a| a.session.as_deref() == Some(s))
}

/// Whether `settlement` counts to close a proposal with proposer `acts` under
/// `policy` (Law W + `no_session_settles_nothing`).
pub fn settlement_counts(policy: &Policy, acts: &[ActRecord], s: &Settlement) -> bool {
    let settler_session = s.session.as_deref().or(s.author.session.as_deref());
    if s.outcome == "dropped" && is_own_claim(acts, settler_session) {
        return true;
    }
    if !counts(policy, Act::Settle, s.author.witness) {
        return false;
    }
    if author(s.author.witness) == Author::Operator {
        return true;
    }
    let Some(sess) = settler_session.filter(|sess| !sess.is_empty()) else {
        return false;
    };
    if s.outcome == "accepted" && acts.iter().any(|a| a.session.as_deref() == Some(sess)) {
        return false;
    }
    true
}

/// Refuse `proposals accept` when `stamp` may not settle `acts` under `policy`.
pub fn check_accept(
    policy: &Policy,
    acts: &[ActRecord],
    stamp: &Stamp,
    caller_session: Option<&str>,
) -> Result<()> {
    let who = author(stamp.witness);
    if !counts(policy, Act::Settle, stamp.witness) {
        return Err(KbError::Refused(match who {
            Author::Unwitnessed => {
                "an unwitnessed settlement counts for nothing: accept from another session or as the operator in the harness"
                    .into()
            }
            Author::Model => {
                "only the operator may settle proposals here (settled_from in .writfold/kb.toml)"
                    .into()
            }
            Author::Operator => {
                "settlement is disabled by settled_from in .writfold/kb.toml".into()
            }
        }));
    }
    if who == Author::Operator {
        return Ok(());
    }
    let sess = caller_session
        .or(stamp.session.as_deref())
        .filter(|s| !s.is_empty());
    let Some(sess) = sess else {
        return Err(KbError::Refused(
            "a settlement without a session cannot be told from the proposer's own and counts for nothing"
                .into(),
        ));
    };
    if acts.iter().any(|a| a.session.as_deref() == Some(sess)) {
        return Err(KbError::Refused(
            "a session cannot accept its own proposal; another session or the operator may accept it"
                .into(),
        ));
    }
    Ok(())
}

/// Refuse `proposals drop` when `stamp` is neither dropping its own claim
/// (`Act::DropOwn`) nor allowed to settle another's (`Act::Settle`).
pub fn check_drop(
    policy: &Policy,
    acts: &[ActRecord],
    stamp: &Stamp,
    caller_session: Option<&str>,
) -> Result<()> {
    let sess = caller_session.or(stamp.session.as_deref());
    if is_own_claim(acts, sess) {
        return Ok(());
    }
    let who = author(stamp.witness);
    if !counts(policy, Act::Settle, stamp.witness) {
        return Err(KbError::Refused(match who {
            Author::Unwitnessed => {
                "an unwitnessed drop of another's proposal counts for nothing: drop from the proposing session, another session, or as the operator"
                    .into()
            }
            Author::Model => {
                "only the operator may drop another session's proposal here (settled_from in .writfold/kb.toml)"
                    .into()
            }
            Author::Operator => {
                "settlement is disabled by settled_from in .writfold/kb.toml".into()
            }
        }));
    }
    if who != Author::Operator && sess.filter(|s| !s.is_empty()).is_none() {
        return Err(KbError::Refused(
            "a settlement without a session counts for nothing".into(),
        ));
    }
    Ok(())
}
