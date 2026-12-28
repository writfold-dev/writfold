//! `proposals accept` for an alias proposal (#22): the reported phrase is
//! looked up again against the current KB and the target's bytes compared
//! with those seen when it was proposed; [`writfold_core::miss::accept`]
//! (proved) decides. The write edits only the target's `aliases` front
//! matter, through the ordinary atomic protocol, which checks the bytes
//! again under the lock; the proposal is removed only after it is
//! published. A retry after the write and before the removal finds the
//! alias already there and only clears the queue. Reading, the edit and
//! the answer are tested IO.
use super::alias::{self, Looked};
use super::{Pending, Stores};
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output};
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec, Resolved};
use crate::parse::list;
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, atomic};
use serde_json::Value;
use writfold_core::miss::{Accept, Offer, Owner};
use writfold_sources::documents::parse_document;

/// What the recheck found.
struct Checked {
    rec: Rec,
    text: String,
    owner: Owner,
    looked: Looked,
    pin: bool,
}

fn arg(pending: &Pending, key: &str) -> Result<String> {
    (pending.proposal.args.get(key).and_then(Value::as_str))
        .map(str::to_owned)
        .ok_or_else(|| KbError::Usage(format!("the alias proposal has no {key}")))
}

/// Whether the target's own `aliases` front matter holds the phrase.
fn carries(text: &str, phrase: &str) -> bool {
    parse_document(text.to_owned())
        .ok()
        .and_then(|doc| doc.field("aliases").map(list))
        .is_some_and(|aliases| aliases.iter().any(|a| a.trim() == phrase))
}

/// Who the phrase names exactly now.
fn owner(session: &Session<'_>, phrase: &str, rec: &Rec, text: &str) -> Result<Owner> {
    Ok(match query::resolve(&session.conn, phrase)? {
        Resolved::None => Owner::Nobody,
        Resolved::One(one) if one.id == rec.id && carries(text, phrase) => Owner::This,
        _ => Owner::Other,
    })
}

fn check(session: &Session<'_>, found: &Pending) -> Result<Checked> {
    let (target, phrase) = (arg(found, "target")?, arg(found, "phrase")?);
    let rec = query::record(&session.conn, &target)?.ok_or_else(|| {
        KbError::Refused(format!(
            "{target} is no longer in the KB; nothing was written, the proposal is kept"
        ))
    })?;
    let text = session
        .text(&rec.path)
        .ok_or_else(|| KbError::Refused(format!("{} cannot be read", rec.path)))?;
    let owner = owner(session, &phrase, &rec, &text)?;
    let looked = alias::look(session, &phrase, &rec)?;
    let pin = atomic::digest(text.as_bytes()) == arg(found, "digest")?;
    Ok(Checked {
        rec,
        text,
        owner,
        looked,
        pin,
    })
}

/// Why an accept was refused.
fn refusal(c: &Checked, id: &str, phrase: &str) -> String {
    let why = if c.owner == Owner::Other {
        format!("{phrase:?} now names {} exactly", c.looked.exact.join(", "))
    } else if c.looked.offer != Offer::Offer {
        alias::why_not(&c.looked, &c.rec.id, phrase)
    } else {
        format!("{} changed since the alias was proposed", c.rec.path)
    };
    format!(
        "proposal {id}: {why}; nothing was written, the proposal is kept (drop it, or edit the aliases in Git)"
    )
}

/// The `aliases` value with the phrase added, every other item as written.
fn added(current: Option<&str>, phrase: &str) -> String {
    let current = current.map(str::trim).unwrap_or_default();
    match current.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        Some(inner) if inner.trim().is_empty() => format!("[{phrase}]"),
        Some(inner) => format!("[{}, {phrase}]", inner.trim_end()),
        None if current.is_empty() => format!("[{phrase}]"),
        None => format!("[{current}, {phrase}]"),
    }
}

/// The edit: the target's `aliases` with the phrase added, replacing the
/// bytes seen when it was proposed (re-checked under the lock).
fn op(c: &Checked, phrase: &str, expected: String) -> Result<Op> {
    let doc = parse_document(c.text.clone())
        .map_err(|e| KbError::Refused(format!("{} does not parse: {e}", c.rec.path)))?;
    let value = added(doc.field("aliases"), phrase);
    let edited = doc
        .update_fields(&[("aliases", Some(&value))])
        .map_err(|e| KbError::Usage(format!("cannot edit {}: {e}", c.rec.path)))?;
    Ok(Op::Replace {
        path: c.rec.path.clone(),
        expected,
        bytes: edited.as_bytes().to_vec(),
    })
}

/// Accept one alias proposal.
pub(super) fn accept(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    stores: &Stores,
    found: &Pending,
    now: i64,
) -> Result<Output> {
    let id = &found.proposal.id;
    let phrase = arg(found, "phrase")?;
    let checked = {
        let session = Session::open(ws, Some(tool), false, now)?;
        check(&session, found)?
    };
    let decided = writfold_core::miss::accept(
        checked.owner,
        checked.looked.offer == Offer::Offer,
        checked.pin,
    );
    let mut answer = Answer::default();
    match decided {
        Accept::Refuse => return Err(KbError::Refused(refusal(&checked, id, &phrase))),
        Accept::AlreadyApplied => {
            stores.remove(found)?;
            answer.notes.push(format!(
                "{phrase:?} is already an alias of {} alone; nothing was written, proposal {id} removed from the queue",
                checked.rec.id
            ));
        }
        Accept::Apply => {
            let op = op(&checked, &phrase, arg(found, "digest")?)?;
            crate::write::apply(ws, &stores.state, "proposal accept", &[op], probe)?;
            stores.remove(found)?;
            answer.notes.push(format!(
                "alias {phrase:?} added to {}; proposal {id} accepted and removed from the queue. Written to the work tree; commit it to share it",
                checked.rec.path
            ));
        }
    }
    let session = Session::open(ws, Some(tool), false, now)?;
    if let Some(rec) = query::record(&session.conn, &checked.rec.id)? {
        answer
            .rows
            .push(crate::vocab::row::record_row(&session, &rec));
    }
    answer.words.push(("accept", word(decided).to_owned()));
    let frame = Frame {
        verb: "proposals-accept".into(),
        args: vec![id.clone()],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

fn word(accept: Accept) -> &'static str {
    match accept {
        Accept::Apply => "applied",
        Accept::AlreadyApplied => "already-applied",
        Accept::Refuse => "refused",
    }
}

#[cfg(test)]
mod tests {
    use super::added;

    #[test]
    fn the_phrase_is_added_to_the_list_as_written() {
        assert_eq!(added(None, "slow flush"), "[slow flush]");
        assert_eq!(added(Some(" [] "), "x"), "[x]");
        assert_eq!(added(Some("[a, \"b c\"]"), "x"), "[a, \"b c\", x]");
        assert_eq!(added(Some("a"), "x"), "[a, x]");
    }
}
