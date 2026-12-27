//! `propose alias TARGET --phrase P` (#22, RFC
//! `docs/rfcs/2026-11-21-reviewed-lookup-misses.md`): a lookup miss the
//! caller reports, after finding the record some other way, as a local
//! proposal to add the phrase to the target's `aliases`.
//!
//! Nothing records phrases on its own: not `find`, not a hook, not a
//! citation. The reported phrase is looked up again against the current
//! KB, as an unscoped `find` with suggestions dropped, and
//! [`writfold_core::miss::propose`] (proved) decides from that lookup.
//! The proposal is local only, even under the tracked marker, so the
//! phrase reaches no tracked file before it is accepted. Every report
//! shows a `find --eval` row to keep in a reviewed query file by hand.
//! Looking up, numbering the records and the rows are tested IO.
use super::{CAP, Pending, Proposal, Store, Stores, inbox};
use crate::emit::{Answer, More, Row};
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use crate::verbs::find::{self, Filter};
use crate::write::Probe;
use serde_json::{Map, Value};
use writfold_core::miss::{FIRST, Offer};

/// The proposal kind.
pub const KIND: &str = "alias";

/// `propose alias TARGET --phrase P`.
#[derive(Clone, Debug)]
pub struct ProposeAlias {
    pub target: String,
    pub phrase: String,
    /// `--session`, else `$WRITFOLD_SESSION` (read by the CLI).
    pub session: Option<String>,
}

/// The phrase looked up again for one target.
pub(super) struct Looked {
    /// The IDs of `find`'s first [`FIRST`] actual rows.
    pub first: Vec<String>,
    /// The records the phrase resolves to exactly.
    pub exact: Vec<String>,
    pub offer: Offer,
}

/// The target as the caller named it: one record, else refused.
pub(super) fn target(session: &Session<'_>, named: &str) -> Result<Rec> {
    match query::resolve(&session.conn, named.trim())? {
        Resolved::One(rec) => Ok(*rec),
        Resolved::Many(found) => {
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            Err(KbError::Refused(format!(
                "{named:?} names {}; pass one ID",
                ids.join(", ")
            )))
        }
        Resolved::None => Err(KbError::Refused(format!("no record {named:?} in the KB"))),
    }
}

/// A phrase an alias list can hold: one line, no comma, bracket or quote.
fn phrase(text: &str) -> Result<String> {
    let text = crate::write::one_line("--phrase", text)?;
    if text.contains([',', '[', ']', '"', '\'']) {
        return Err(KbError::Usage(
            "--phrase is written into an aliases list: it takes no comma, bracket or quote".into(),
        ));
    }
    Ok(text)
}

/// Look the phrase up as an unscoped `find` does and judge it for `rec`.
pub(super) fn look(session: &Session<'_>, phrase: &str, rec: &Rec) -> Result<Looked> {
    let exact = match query::resolve(&session.conn, phrase)? {
        Resolved::None => Vec::new(),
        Resolved::One(one) => vec![one.id],
        Resolved::Many(found) => found.into_iter().map(|r| r.id).collect(),
    };
    let mut answer = find::find(session, phrase, &Filter::default(), false)?;
    // A suggestion is neither a hit nor an identified target.
    answer.rows.retain(|r| r.matched_on != Some("suggestion"));
    let ids: Vec<String> = answer.rows.into_iter().map(|r| r.id).collect();
    let mut names = vec![rec.id.clone()];
    let mut hits = Vec::new();
    for id in &ids {
        let at = names.iter().position(|n| n == id).unwrap_or_else(|| {
            names.push(id.clone());
            names.len() - 1
        });
        hits.push(u32::try_from(at).unwrap_or(u32::MAX));
    }
    let eligible = rec.path.ends_with(".md");
    let offer = writfold_core::miss::propose(&hits, 0, eligible, exact.len());
    Ok(Looked {
        first: ids.into_iter().take(FIRST).collect(),
        exact,
        offer,
    })
}

/// The `find --eval` line for a reported pair.
pub(super) fn eval_row(phrase: &str, target: &str, missed: bool) -> String {
    let note = if missed {
        "real miss: caller identified target"
    } else {
        "reported pair: caller identified target"
    };
    // In the order the query file documents: query, expect, note.
    let quoted = |text: &str| Value::String(text.to_owned()).to_string();
    format!(
        "{{\"query\":{},\"expect\":[{}],\"note\":{}}}",
        quoted(phrase),
        quoted(target),
        quoted(note)
    )
}

fn more(label: &'static str, text: String) -> More {
    More {
        label,
        text,
        ..More::default()
    }
}

/// The lines every alias row carries: the phrase, the first rows, the KB
/// pin they were seen at and the eval row.
pub(super) fn mores(args: &Map<String, Value>) -> Vec<More> {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
    let first: Vec<&str> = (args.get("first").and_then(Value::as_array))
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let shown = if first.is_empty() {
        "nothing".to_owned()
    } else {
        first.join(", ")
    };
    vec![
        more("phrase", text("phrase").to_owned()),
        more("first", shown),
        more("pin", text("pin").to_owned()),
        more("eval", eval_row(text("phrase"), text("target"), true)),
    ]
}

/// Why a reported pair is not queued.
pub(super) fn why_not(looked: &Looked, target: &str, phrase: &str) -> String {
    match looked.offer {
        Offer::Named => format!(
            "{phrase:?} already names {} exactly: an alias would collide with it",
            looked.exact.join(", ")
        ),
        Offer::Found => {
            let rank = looked
                .first
                .iter()
                .position(|id| id == target)
                .map_or(0, |i| i + 1);
            format!("{target} is already row {rank} of find {phrase:?}: not a miss")
        }
        Offer::Ineligible => format!(
            "{target} is not a Markdown record, so it has no aliases front matter; edit its aliases in Git"
        ),
        Offer::Offer => String::new(),
    }
}

/// The proposal for a qualifying pair: its ID covers the target and the
/// phrase only, so reporting the same pair again leaves one proposal.
fn proposal(
    session: &Session<'_>,
    p: &ProposeAlias,
    rec: &Rec,
    phrase: &str,
    looked: &Looked,
) -> Result<Proposal> {
    let text = session
        .text(&rec.path)
        .ok_or_else(|| KbError::Refused(format!("{} cannot be read", rec.path)))?;
    let mut args = Map::new();
    args.insert("target".into(), Value::String(rec.id.clone()));
    args.insert("phrase".into(), Value::String(phrase.to_owned()));
    let id = super::digest(KIND, &args);
    args.insert("path".into(), Value::String(rec.path.clone()));
    let digest = crate::write::atomic::digest(text.as_bytes());
    args.insert("digest".into(), Value::String(digest));
    args.insert("pin".into(), Value::String(session.pin.label()));
    let first = looked.first.iter().cloned().map(Value::String).collect();
    args.insert("first".into(), Value::Array(first));
    Ok(Proposal {
        id,
        kind: KIND.to_owned(),
        args,
        session: p.session.clone(),
        run: None,
        created: crate::time::stamp(session.now),
    })
}

/// Report a pair: queue it locally when [`writfold_core::miss::propose`]
/// offers it, else say why (exit 2). Either way the eval row is shown.
pub(super) fn propose(
    session: &Session<'_>,
    stores: &Stores,
    p: &ProposeAlias,
    probe: Probe,
) -> Result<Answer> {
    if let Some(id) = &p.session
        && !crate::draft::valid_session(id)
    {
        return Err(KbError::Usage(format!("{id:?} is not a session ID")));
    }
    let phrase = phrase(&p.phrase)?;
    let rec = target(session, &p.target)?;
    let looked = look(session, &phrase, &rec)?;
    let mut answer = Answer::default();
    answer.words.push(("offer", word(looked.offer).to_owned()));
    if looked.offer != Offer::Offer {
        let mut row = crate::vocab::row::record_row(session, &rec);
        row.more.push(more("phrase", phrase.clone()));
        row.more.push(more("first", listed(&looked.first)));
        row.more.push(more(
            "eval",
            eval_row(&phrase, &rec.id, looked.offer != Offer::Found),
        ));
        answer.rows.push(row);
        answer.flagged = true;
        answer.notes.push(format!(
            "{}; nothing was queued",
            why_not(&looked, &rec.id, &phrase)
        ));
        return Ok(answer);
    }
    let proposal = proposal(session, p, &rec, &phrase, &looked)?;
    if !stores.holds(Store::Local, &proposal.id) {
        let held = super::of_session(stores, p.session.as_deref());
        if held >= CAP {
            let who = p.session.as_deref().unwrap_or("(no session)");
            return Err(KbError::Refused(format!(
                "session {who} already holds {held} pending proposals, the cap is {CAP}: accept or drop one first (`writfold kb proposals list`)"
            )));
        }
    }
    let (saved, _) = stores.save(Store::Local, &proposal, probe)?;
    if let Some(found) = stores.find(&proposal.id)? {
        answer.rows.push(row(&found));
    }
    let id = &proposal.id;
    answer.notes.push(match saved {
        super::Saved::Existing => "the same pair is already proposed; nothing was written".into(),
        super::Saved::New => format!(
            "queued locally (untracked, never in the work tree; lost with this clone). Accept with `writfold kb proposals accept {id}` when the user asks; keeping the eval row is a separate choice"
        ),
    });
    Ok(answer)
}

fn listed(ids: &[String]) -> String {
    if ids.is_empty() {
        "nothing".into()
    } else {
        ids.join(", ")
    }
}

/// The trailer word of an offer.
pub(super) fn word(offer: Offer) -> &'static str {
    match offer {
        Offer::Offer => "offer",
        Offer::Named => "named",
        Offer::Found => "found",
        Offer::Ineligible => "ineligible",
    }
}

/// A pending alias proposal's row: the queue's row and the alias lines.
pub(super) fn row(found: &Pending) -> Row {
    let mut row = inbox::row(found);
    row.more.extend(mores(&found.proposal.args));
    row
}

/// The summary line of an alias proposal.
pub fn summary(args: &Map<String, Value>) -> String {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
    format!("alias {:?} for {}", text("phrase"), text("target"))
}

#[cfg(test)]
mod tests {
    use super::{eval_row, phrase};

    #[test]
    fn phrases_and_eval_rows() {
        assert_eq!(
            phrase("  slow ledger flush ").ok().as_deref(),
            Some("slow ledger flush")
        );
        assert!(phrase("a, b").is_err() && phrase("x]").is_err() && phrase(" ").is_err());
        assert_eq!(
            eval_row("slow ledger flush", "HBR-101", true),
            r#"{"query":"slow ledger flush","expect":["HBR-101"],"note":"real miss: caller identified target"}"#
        );
    }
}
