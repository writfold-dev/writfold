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
//! (pre-alpha: no reader for older formats, #496). The one that stands is [`writfold_core::order::newest`], so no
//! clock decides which waiver or attestation is newest (#15).
use super::receipt::canonical;
use crate::error::{KbError, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::gate::{Said, Statements, about, statements};
use writfold_core::order::{self, Keyed};

pub const SCHEMA: &str = "writfold-statement/1";
/// The directory, under a run or a candidate, that holds statements.
pub const DIR: &str = "statements";
/// The longest statement or reason kept.
const MAX_TEXT: usize = 2000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Attested,
    Waived,
    /// `gate withdraw --about` (#1215): the run no longer answers for one
    /// subject of a gate. It meets nothing.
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
    /// The text values of the subject it is about (#1215), for a gate that
    /// declares some; `None` otherwise, so the statement keeps its bytes.
    pub about: Option<super::about::Values>,
    /// A withdrawal's receipts: the digests of the subject's valid ones when
    /// it was made. Empty for every other kind.
    pub seen: Vec<String>,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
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

/// The statement's bytes: two-space JSON ending in a line break, with a
/// digest over the canonical form of the other fields.
pub fn bytes(s: &Statement) -> Vec<u8> {
    let mut value = json!({
        "schema": SCHEMA,
        "kind": s.kind.name(),
        "obligation": s.obligation,
        "run": s.run,
        "subject": {"name": s.subject, "commit": s.commit, "content": s.content},
        "definition": s.definition,
        "text": s.text,
        "by": s.by,
        "recorded": s.recorded,
    });
    if let Value::Object(map) = &mut value {
        map.insert("seq".into(), json!(s.seq));
    }
    if let (Value::Object(map), Some(about)) = (&mut value, &s.about) {
        map.insert("about".into(), super::about::to_json(about));
    }
    if let (Value::Object(map), Kind::Withdrawn) = (&mut value, s.kind) {
        map.insert("seen".into(), json!(s.seen));
    }
    if let (Value::Object(map), Some(session)) = (&mut value, &s.session) {
        map.insert("session".into(), json!(session));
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
        other => {
            return Err(format!("kind {other} is not attested, waived or withdrawn"));
        }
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
    let about = super::about::parse(&value)?;
    if kind == Kind::Withdrawn && about.is_none() {
        return Err("a withdrawal names what it is about".into());
    }
    Ok(Statement {
        kind,
        obligation,
        run: filed_run,
        subject: text_at(&value, &["subject", "name"])?,
        commit,
        content: text_at(&value, &["subject", "content"])?,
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
        about,
        seen: seen_of(&value, kind)?,
    })
}

/// `seen`: a withdrawal's list of receipt digests, which may be empty.
fn seen_of(value: &Value, kind: Kind) -> std::result::Result<Vec<String>, String> {
    if kind != Kind::Withdrawn {
        return Ok(Vec::new());
    }
    let wrong = || "seen is not a list of receipt digests".to_owned();
    let list = value
        .get("seen")
        .and_then(Value::as_array)
        .ok_or_else(wrong)?;
    list.iter()
        .map(|d| d.as_str().map(str::to_owned).ok_or_else(wrong))
        .collect()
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
            let parsed = std::fs::read_to_string(root.join(&path))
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
/// kernel's summary, and the newest current attestation and waiver.
pub struct Summary<'a> {
    pub statements: Statements,
    pub attested: Option<(&'a Filed, &'a Statement)>,
    pub waived: Option<(&'a Filed, &'a Statement)>,
    /// A waiver exists but is about other content or another definition.
    pub waiver_moved: bool,
}

/// Summarise the valid statements about `obligation` on `subject` that
/// `binding` binds: the ones about the same thing (#1215). A withdrawal is
/// neither an attestation nor a waiver and takes no part.
pub fn summary<'a>(
    filed: &'a [Filed],
    obligation: &str,
    subject: &str,
    (definition, content): (&str, &str),
    binding: &super::about::Binding,
) -> Summary<'a> {
    let mut mine: Vec<(&Filed, &Statement)> = filed
        .iter()
        .filter_map(|f| f.parsed.as_ref().ok().map(|s| (f, s)))
        .filter(|(_, s)| s.obligation == obligation && s.kind != Kind::Withdrawn)
        .filter(|(_, s)| binding.binds(true, s.about.as_ref()))
        .collect();
    mine.sort_by(|a, b| writfold_core::order::cmp((a.1.seq, &a.0.name), (b.1.seq, &b.0.name)));
    let (definition, content) = (definition.as_bytes(), content.as_bytes());
    let said: Vec<Said> = mine
        .iter()
        .map(|(_, s)| Said {
            attested: s.kind == Kind::Attested,
            definition: s.definition.as_bytes().to_vec(),
            content: s.content.as_bytes().to_vec(),
            bound: writfold_core::gate::bound(true, s.subject == subject, true),
        })
        .collect();
    // Which file stands is the newest one the kernel's `about` admits.
    let current = |s: &Statement| {
        s.subject == subject
            && about(
                s.definition.as_bytes(),
                s.content.as_bytes(),
                definition,
                content,
            )
    };
    let newest = |kind: Kind| {
        let keyed: Vec<Keyed> = (mine.iter())
            .map(|(f, s)| Keyed {
                seq: s.seq,
                name: f.name.as_bytes().to_vec(),
                stands: s.kind == kind && current(s),
            })
            .collect();
        order::newest(&keyed).and_then(|i| mine.get(i).copied())
    };
    let attested = newest(Kind::Attested);
    let waived = newest(Kind::Waived);
    Summary {
        statements: statements(&said, definition, content),
        attested,
        waived,
        waiver_moved: waived.is_none()
            && mine
                .iter()
                .any(|(_, s)| s.kind == Kind::Waived && s.subject == subject),
    }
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
mod tests {
    use super::{Kind, Statement, bytes, parse};

    fn sample() -> Statement {
        Statement {
            kind: Kind::Waived,
            obligation: "unit".into(),
            run: "run-1".into(),
            subject: "demo".into(),
            commit: Some("abc".into()),
            content: "sha256:00".into(),
            definition: "sha256:11".into(),
            text: "flaky on this host; CI covers it".into(),
            by: "owner".into(),
            session: None,
            recorded: "2026-11-11T00:00:00Z".into(),
            seq: 1,
            about: None,
            seen: Vec::new(),
        }
    }

    #[test]
    fn a_session_is_kept_and_absent_keeps_the_bytes() -> Result<(), String> {
        let plain = String::from_utf8(bytes(&sample())).map_err(|e| e.to_string())?;
        assert!(!plain.contains("\"session\""));
        let mut s = sample();
        s.session = Some("3f9c-a".into());
        let text = String::from_utf8(bytes(&s)).map_err(|e| e.to_string())?;
        let back = parse(&text, "run-1", "unit-x.json")?;
        assert_eq!(back.session.as_deref(), Some("3f9c-a"));
        Ok(())
    }

    #[test]
    fn statements_round_trip_and_edits_are_invalid() -> Result<(), String> {
        let text = String::from_utf8(bytes(&sample())).map_err(|e| e.to_string())?;
        let back = parse(&text, "run-1", "unit-x.json")?;
        assert_eq!(
            (back.kind, back.text.as_str()),
            (Kind::Waived, sample().text.as_str())
        );
        assert!(
            parse(
                &text.replace("\"waived\"", "\"attested\""),
                "run-1",
                "unit-x.json"
            )
            .is_err()
        );
        assert!(parse(&text, "run-2", "unit-x.json").is_err());
        assert!(parse(&text, "run-1", "lint-x.json").is_err());
        Ok(())
    }
}
