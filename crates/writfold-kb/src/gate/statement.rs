//! Statements: the two obligation classes that are not checks. An
//! `attested` statement is what a human or an agent says they did ("I read
//! this for tone"); a `waived` statement sets an obligation aside, with a
//! reason. Both are recorded as such, shown under their own names, and
//! never counted as a passing check ([`writfold_core::gate::standing`]).
//!
//! One JSON file per statement, written create-new through the write
//! protocol: `runs/<run>/statements/<gate>-<time>-<hex>.json` for a gate,
//! `runs/<run>/deliveries/<candidate>/statements/<check>-<time>-<hex>.json`
//! for a delivery check. A statement binds the obligation's definition
//! digest and the subject's content digest (a gate's scope digest, a
//! candidate's bytes), so it stops standing once either moves, like a
//! receipt. Who made it is `by`, as given; Writfold cannot check it.
//!
//! Since v0.6.0-dev.12 a statement carries `seq`, one more than the highest
//! among the statements already filed for its obligation there, and they
//! are ordered by (`seq`, file name) as receipts are
//! ([`writfold_core::order`]); one without it is not a statement
//! (pre-alpha: no reader for older formats, #496). Which statement stands
//! is decided by causal heads (`saw`, or pre-`saw` consecutive `seq`)
//! through [`writfold_core::order::deciding`], so no clock decides (#15, #1818).
use super::receipt::canonical;
use crate::error::{KbError, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::gate::{Said, Statements, about, statements};
use writfold_core::order;

pub const SCHEMA: &str = "writfold-statement/1";
/// The directory, under a run or a candidate, that holds statements.
pub const DIR: &str = "statements";
/// The longest statement or reason kept.
const MAX_TEXT: usize = 2000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Attested,
    Waived,
    /// A withdrawal of an attestation or waiver on these bytes (#1818).
    Withdrawn,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Attested => "attested",
            Kind::Waived => "waived",
            Kind::Withdrawn => "withdrawn",
        }
    }
}

/// One statement, as written and as read back.
#[derive(Clone, Debug)]
pub struct Statement {
    pub kind: Kind,
    /// The gate ID or delivery check name.
    pub obligation: String,
    pub run: String,
    /// The subject: a repository name (gates) or a candidate ID.
    pub subject: String,
    /// The subject repository's commit (gates only).
    pub commit: Option<String>,
    /// The digest of the subject's content: a scope digest or the
    /// candidate's bytes.
    pub content: String,
    /// The form of a scope digest ([`super::subject::FORM`]); `None` for a
    /// candidate's bytes, and read as form 1 for a gate's statement that
    /// says none.
    pub form: Option<u64>,
    /// The obligation's definition digest.
    pub definition: String,
    /// The statement (attested) or the reason (waived).
    pub text: String,
    pub by: String,
    /// The session the statement was written in, as given (`session_id`,
    /// `$WRITFOLD_SESSION`); text beside `by`, judged by nothing (#186).
    pub session: Option<String>,
    pub recorded: String,
    /// The order among the obligation's statements, from 1.
    pub seq: u64,
    /// The statements its writer had seen ([`super::saw`]); `None` for
    /// pre-`saw` statements judged by consecutive `seq`.
    pub saw: Option<Vec<String>>,
    /// Witnessed author stamp (#1846); `None` when omitted in legacy tests.
    pub author: Option<crate::author::Stamp>,
}

impl Statement {
    /// Effective author per RFC (`author` field, else `session` marker, else unwitnessed).
    pub fn effective_author(&self) -> crate::author::Stamp {
        if let Some(a) = &self.author {
            return a.clone();
        }
        match &self.session {
            Some(s) if !s.is_empty() => crate::author::Stamp::marker(s.clone()),
            _ => crate::author::Stamp::unwitnessed(),
        }
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::hex::hex(&Sha256::digest(bytes)))
}

/// Check the free-text fields of a statement before writing it.
pub fn check_text(flag: &str, text: &str) -> Result<String> {
    let text = crate::write::one_line(flag, text)?;
    if text.chars().count() > MAX_TEXT {
        return Err(KbError::Usage(format!(
            "{flag} is longer than {MAX_TEXT} characters"
        )));
    }
    Ok(text)
}

/// What a statement is about; the digest's form only when it has one.
fn subject(s: &Statement) -> Value {
    let mut about = json!({"name": s.subject, "commit": s.commit, "content": s.content});
    if let (Some(form), Some(map)) = (s.form, about.as_object_mut()) {
        map.insert("form".into(), form.into());
    }
    about
}

/// The statement's bytes: two-space JSON ending in a line break, with a
/// digest over the canonical form of the other fields.
pub fn bytes(s: &Statement) -> Vec<u8> {
    let mut value = json!({
        "schema": SCHEMA,
        "kind": s.kind.name(),
        "obligation": s.obligation,
        "run": s.run,
        "subject": subject(s),
        "definition": s.definition,
        "text": s.text,
        "by": s.by,
        "recorded": s.recorded,
    });
    if let Value::Object(map) = &mut value {
        map.insert("seq".into(), json!(s.seq));
        if let Some(saw) = &s.saw {
            map.insert("saw".into(), json!(saw));
        }
    }
    if let (Value::Object(map), Some(session)) = (&mut value, &s.session) {
        map.insert("session".into(), json!(session));
    }
    if let (Value::Object(map), Some(author)) = (&mut value, &s.author) {
        map.insert("author".into(), author.to_json());
    }
    let digest = sha(canonical(&value).as_bytes());
    if let Value::Object(map) = &mut value {
        map.insert("digest".into(), Value::String(digest));
    }
    let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
    out.push(b'\n');
    out
}

fn text_at(value: &Value, path: &[&str]) -> std::result::Result<String, String> {
    path.iter()
        .try_fold(value, |v, k| v.get(k))
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is missing or not a one-line string", path.join(".")))
}

/// Read one statement of `run` filed as `name` (`<obligation>-….json`).
pub fn parse(text: &str, run: &str, name: &str) -> std::result::Result<Statement, String> {
    let mut value: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    let claimed = value
        .as_object_mut()
        .ok_or("not a JSON object")?
        .remove("digest");
    if text_at(&value, &["schema"])? != SCHEMA {
        return Err(format!("schema is not {SCHEMA}"));
    }
    if claimed.as_ref().and_then(Value::as_str) != Some(sha(canonical(&value).as_bytes()).as_str())
    {
        return Err("its digest does not match its content".into());
    }
    let kind = match text_at(&value, &["kind"])?.as_str() {
        "attested" => Kind::Attested,
        "waived" => Kind::Waived,
        "withdrawn" => Kind::Withdrawn,
        other => return Err(format!("kind {other} is not attested, waived or withdrawn")),
    };
    let obligation = text_at(&value, &["obligation"])?;
    let filed_run = text_at(&value, &["run"])?;
    if filed_run != run || !name.starts_with(&format!("{obligation}-")) {
        return Err("its run or obligation does not match where it is filed".into());
    }
    let commit = match value.pointer("/subject/commit") {
        Some(Value::Null) | None => None,
        Some(_) => Some(text_at(&value, &["subject", "commit"])?),
    };
    Ok(Statement {
        kind,
        obligation,
        run: filed_run,
        subject: text_at(&value, &["subject", "name"])?,
        commit,
        content: text_at(&value, &["subject", "content"])?,
        form: value.pointer("/subject/form").and_then(Value::as_u64),
        definition: text_at(&value, &["definition"])?,
        text: text_at(&value, &["text"])?,
        by: text_at(&value, &["by"])?,
        session: match value.get("session") {
            None => None,
            Some(_) => Some(text_at(&value, &["session"])?),
        },
        recorded: text_at(&value, &["recorded"])?,
        seq: value
            .get("seq")
            .and_then(Value::as_u64)
            .filter(|n| *n > 0)
            .ok_or("seq is missing or not a count")?,
        saw: super::saw::read(&value),
        author: value
            .get("author")
            .map(|_| crate::author::Stamp::read_json(&value)),
    })
}

/// One more than the highest `seq` among `filed`'s valid statements about
/// `obligation` (attested and waived alike).
pub fn next_seq(filed: &[Filed], obligation: &str) -> u64 {
    (filed.iter())
        .filter_map(|f| f.parsed.as_ref().ok())
        .filter(|s| s.obligation == obligation)
        .map(|s| s.seq)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// One statement file.
pub struct Filed {
    /// KB-relative path.
    pub path: String,
    pub name: String,
    pub parsed: std::result::Result<Statement, String>,
}

/// Every statement file under `<dir>/statements/` (KB-relative `dir`), by
/// name.
pub fn filed(root: &Path, dir: &str, run: &str) -> Vec<Filed> {
    let (names, fault) =
        crate::gate::discover::evidence(&root.join(dir).join(DIR), crate::gate::discover::list);
    let mut filed: Vec<Filed> = names
        .into_iter()
        // Set-aside statements have their own reader (#240).
        .filter(|name| !name.starts_with(super::set_aside::PREFIX))
        .map(|name| {
            let path = format!("{dir}/{DIR}/{name}");
            let parsed = crate::files::text(root.join(&path))
                .map_err(|e| format!("unreadable ({e})"))
                .and_then(|text| parse(&text, run, &name));
            Filed { path, name, parsed }
        })
        .collect();
    filed.extend(fault.map(|why| Filed {
        path: format!("{dir}/{DIR}"),
        name: String::new(),
        parsed: Err(crate::gate::discover::unlisted_evidence(&why)),
    }));
    filed
}

/// What the statements say about one obligation on one subject: the
/// kernel's summary, and the deciding current attestation, waiver or
/// withdrawal.
pub struct Summary<'a> {
    pub statements: Statements,
    pub attested: Option<(&'a Filed, &'a Statement)>,
    pub waived: Option<(&'a Filed, &'a Statement)>,
    /// A current attestation or waiver recorded on disk that did not count under Law W (#1847).
    pub untaken: Option<(&'a Filed, &'a Statement)>,
    /// A standing withdrawal head that withholds any concurrent allowance (#1818).
    pub withdrawn: Option<(&'a Filed, &'a Statement)>,
    /// All current statement heads when more than one exists and a withdrawal
    /// stands against another statement (#1818).
    pub conflict: Vec<(&'a Filed, &'a Statement)>,
    /// A waiver exists but is about other content or another definition.
    pub waiver_moved: bool,
    /// The newest statement about this subject under the present
    /// definition: its kind and its digest's form.
    lapsed: Option<(Kind, u64)>,
}

impl Summary<'_> {
    /// Why a gate's statement no longer stands, for its row: a standing
    /// withdrawal (naming conflicting statements when writers did not see
    /// each other), the form of the scope digest it holds, else that a
    /// waiver is about something else.
    pub fn moved_why(&self) -> Option<String> {
        if let Some((_, w)) = self.withdrawn {
            if self.conflict.len() > 1 {
                let parts: Vec<String> = self
                    .conflict
                    .iter()
                    .map(|(f, s)| format!("{} {}", f.name, s.kind.name()))
                    .collect();
                return Some(format!(
                    "{} statements that did not see each other: {}",
                    self.conflict.len(),
                    parts.join(", ")
                ));
            }
            return Some(format!("withdrawn by {}: {}", w.by, w.text));
        }
        let form = self.lapsed.and_then(|(kind, form)| match kind {
            Kind::Attested => super::subject::form_why(form, "the attestation's", "attest again"),
            Kind::Waived => super::subject::form_why(form, "the waiver's", "waive again"),
            Kind::Withdrawn => None,
        });
        let waiver = "a waiver exists, but for other content or another definition";
        form.or_else(|| self.waiver_moved.then(|| waiver.to_owned()))
    }
}

/// Pick the deciding current head of `kind`, when no withdrawal stands.
fn pick_kind<'a>(
    mine: &[(&'a Filed, &'a Statement)],
    head_flags: &[bool],
    current: &[bool],
    kind: Kind,
) -> Option<(&'a Filed, &'a Statement)> {
    let stands: Vec<bool> = mine
        .iter()
        .enumerate()
        .map(|(i, (_, s))| current[i] && s.kind == kind)
        .collect();
    let zeros = vec![0u8; mine.len()];
    order::deciding(head_flags, &stands, &zeros).and_then(|i| mine.get(i).copied())
}

fn statement_act(kind: Kind) -> writfold_core::author::Act {
    match kind {
        Kind::Attested => writfold_core::author::Act::Attest,
        Kind::Waived => writfold_core::author::Act::Waive,
        // Withdrawing a statement lowers standing, so it always counts.
        Kind::Withdrawn => writfold_core::author::Act::Close,
    }
}

fn untaken_current<'a>(
    all: &[(&'a Filed, &'a Statement)],
    policy: &writfold_core::author::Policy,
    def_b: &[u8],
    con_b: &[u8],
) -> Option<(&'a Filed, &'a Statement)> {
    all.iter()
        .rev()
        .find(|(_, s)| {
            s.kind != Kind::Withdrawn
                && about(s.definition.as_bytes(), s.content.as_bytes(), def_b, con_b)
                && !writfold_core::author::counts(
                    policy,
                    statement_act(s.kind),
                    s.effective_author().witness,
                )
        })
        .copied()
}

/// Summarise the valid statements about `obligation` on `subject` using
/// Law W ([`crate::author::taken`]), causal heads ([`super::saw::causal_heads`]),
/// and [`order::deciding`].
pub fn summary<'a>(
    filed: &'a [Filed],
    obligation: &str,
    subject: &str,
    definition: &str,
    content: &str,
    policy: &writfold_core::author::Policy,
) -> Summary<'a> {
    let mut all: Vec<(&Filed, &Statement)> = filed
        .iter()
        .filter_map(|f| f.parsed.as_ref().ok().map(|s| (f, s)))
        .filter(|(_, s)| s.obligation == obligation && s.subject == subject)
        .collect();
    all.sort_by(|a, b| order::cmp((a.1.seq, &a.0.name), (b.1.seq, &b.0.name)));
    let (def_b, con_b) = (definition.as_bytes(), content.as_bytes());
    let untaken = untaken_current(&all, policy, def_b, con_b);
    let counted = crate::author::taken(policy, all, |(_, s)| {
        (statement_act(s.kind), s.effective_author().witness)
    });
    let mine = counted.items();
    let prefix = format!("{obligation}-");
    let any_unread = filed
        .iter()
        .any(|f| f.parsed.is_err() && (f.name.is_empty() || f.name.starts_with(&prefix)));
    let series: Vec<(&str, u64, Option<&[String]>)> = mine
        .iter()
        .map(|(f, s)| (f.name.as_str(), s.seq, s.saw.as_deref()))
        .collect();
    let head_flags = super::saw::causal_heads(&series, any_unread);
    let current: Vec<bool> = mine
        .iter()
        .map(|(_, s)| about(s.definition.as_bytes(), s.content.as_bytes(), def_b, con_b))
        .collect();
    let ranks: Vec<u8> = mine
        .iter()
        .map(|(_, s)| u8::from(s.kind == Kind::Withdrawn))
        .collect();
    let withdrawn = order::deciding(&head_flags, &current, &ranks)
        .and_then(|i| mine.get(i).copied())
        .filter(|(_, s)| s.kind == Kind::Withdrawn);
    let conflict = match withdrawn {
        Some(_) => mine
            .iter()
            .enumerate()
            .filter(|(i, _)| head_flags[*i] && current[*i])
            .map(|(_, pair)| *pair)
            .collect(),
        None => Vec::new(),
    };
    let (attested, waived) = match withdrawn {
        Some(_) => (None, None),
        None => (
            pick_kind(mine, &head_flags, &current, Kind::Attested),
            pick_kind(mine, &head_flags, &current, Kind::Waived),
        ),
    };
    let said: Vec<Said> = mine
        .iter()
        .enumerate()
        .filter(|(i, (_, s))| {
            s.kind != Kind::Withdrawn && (!current[*i] || (head_flags[*i] && withdrawn.is_none()))
        })
        .map(|(_, (_, s))| Said {
            attested: s.kind == Kind::Attested,
            definition: s.definition.as_bytes().to_vec(),
            content: s.content.as_bytes().to_vec(),
            bound: writfold_core::gate::bound(true, true, true),
        })
        .collect();
    let lapsed = (mine.iter().rev())
        .find(|(_, s)| s.definition.as_bytes() == def_b)
        .map(|(_, s)| (s.kind, s.form.unwrap_or(1)));
    Summary {
        statements: statements(&said, def_b, con_b),
        attested,
        waived,
        untaken: untaken.filter(|_| withdrawn.is_none()),
        withdrawn,
        conflict,
        waiver_moved: withdrawn.is_none()
            && waived.is_none()
            && mine.iter().any(|(_, s)| s.kind == Kind::Waived),
        lapsed,
    }
}

/// Explain why an untaken statement did not count under Law W (#1847).
pub fn untaken_why(s: &Statement, config_path: &str) -> String {
    let stamp = s.effective_author();
    let (what, key, verb) = match s.kind {
        Kind::Waived => ("waiver", "waived_from", "sets nothing aside here"),
        Kind::Attested => ("attestation", "attested_from", "does not count here"),
        Kind::Withdrawn => ("withdrawal", "waived_from", "does not count here"),
    };
    let who = match stamp.author() {
        writfold_core::author::Author::Model => format!("a model's {what}"),
        writfold_core::author::Author::Unwitnessed => format!("an unwitnessed {what}"),
        writfold_core::author::Author::Operator => format!("an operator's {what}"),
    };
    format!("{who} {verb} ({key} @{config_path} to change it)")
}

/// The continuation line a standing statement shows: `attested: <text>
/// by <who>` or `waived: <reason> by <who>`, at the statement's file.
pub fn more(f: &Filed, s: &Statement) -> crate::emit::More {
    crate::emit::More {
        extra: Vec::new(),
        status: None,
        label: s.kind.name(),
        text: match &s.session {
            Some(id) => format!("{} (by {} in session {id}, {})", s.text, s.by, s.recorded),
            None => format!("{} (by {}, {})", s.text, s.by, s.recorded),
        },
        path: Some(f.path.clone()),
        line: Some(1),
        flags: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
