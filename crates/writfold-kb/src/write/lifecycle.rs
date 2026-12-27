//! `status ID --set WORD` on an asset (`lifecycle`) or a relationship
//! (`status`) whose kind or relation names a lifecycle (#278, law T said
//! of a user's table). The answer is
//! `life::change(life::way_of(final, same, listed, past), passage::pass(..))`:
//! an edge in `edges` is clean, one in `past` needs `--note` and is a
//! change on the record (`writfold_change` beside the word), nothing
//! leaves a final state, and any other change is refused with the changes
//! the table has from the present state. The file is edited in place
//! ([`super::json_edit`]) against the digest of the bytes read. A record
//! whose kind names no lifecycle is not written, as before; a record a
//! catalog manages is refused (its input is its authority).
use super::gated;
use super::json_edit::{self, Change, Val};
use super::status::SetStatus;
use super::{Op, Plan, atomic::digest, one_line};
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::session::Session;
use crate::time;
use crate::vocab::admit::{admit_state, pending, shown};
use crate::vocab::chain::Taken;
use crate::vocab::places::{Owner, owner};
use crate::vocab::places_rel::Table;
use crate::vocab::{Lifecycle, Need, Vocabulary};
use writfold_core::life::{Way, change, way_of};
use writfold_core::passage::{Passage, pass_named};

/// What a change that records nothing answers a `--by`. A host that writes
/// the author itself asks again without it (#1714).
pub const BY_WITHOUT_NOTE: &str = "--by goes with --note";

fn refused(text: String) -> KbError {
    KbError::Refused(text)
}

/// The key that holds the record's state word and the lifecycle its kind
/// or relation names, when it names one.
pub(crate) fn named(v: &Vocabulary, rec: &Rec) -> Option<(&'static str, String, String)> {
    match rec.kind.as_str() {
        "asset" => match owner(&v.kinds, "", &rec.field("kind")?) {
            Owner::Read(kind) => {
                let Taken::Named(name, ns) = v.lifecycle_of(kind.index) else {
                    return None;
                };
                Some(("lifecycle", name.to_owned(), ns.to_owned()))
            }
            _ => None,
        },
        _ => match owner(&v.relations, "", &rec.field("type")?) {
            Owner::Read(relation) => {
                let life = relation.lifecycle.clone()?;
                Some(("status", life, relation.ns.to_owned()))
            }
            _ => None,
        },
    }
}

/// `deprecated, retired (on the record)`: the changes the table has from
/// `from`.
fn changes_from(l: &Lifecycle, from: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for (_, b) in l.edges.iter().filter(|(a, _)| a == from) {
        out.push(b.clone());
    }
    for (a, b) in l.past.iter().filter(|(a, _)| a == from) {
        if !l.edges.contains(&(a.clone(), b.clone())) {
            out.push(format!("{b} (on the record)"));
        }
    }
    if out.is_empty() {
        format!("nothing leaves {from}")
    } else {
        format!("from {from}: {}", out.join(", "))
    }
}

/// Why a change is refused, or the usage error a clean-only edge gives
/// to `--note`.
fn why_not(l: &Lifecycle, (from, to): (&str, &str), way: Way, noted: bool) -> KbError {
    let at = shown(&l.at);
    match way {
        Way::Clean if noted => KbError::Usage(format!(
            "--note and --by go with a change taken on the record; {from} -> {to} is a clean change in lifecycle {}",
            l.name
        )),
        Way::Past => refused(format!(
            "{from} -> {to} is taken only on the record: add --note TEXT [--by WHO] ({at})"
        )),
        _ if l.finals.iter().any(|f| f == from) => refused(format!(
            "{from} -> {to} is not a change lifecycle {} lists; {from} is final, so nothing leaves it ({at})",
            l.name
        )),
        _ => refused(format!(
            "{from} -> {to} is not a change lifecycle {} lists; {} ({at})",
            l.name,
            changes_from(l, from)
        )),
    }
}

/// The record's text, refused when a catalog manages it.
fn unmanaged_text(session: &Session<'_>, rec: &Rec) -> Result<String> {
    let text = session
        .text(&rec.path)
        .ok_or_else(|| refused(format!("{} cannot be read", rec.path)))?;
    if !matches!(crate::catalog::slots::marker(&text), Ok(None)) {
        return Err(refused(format!(
            "{} is managed by a catalog: its input is its authority, so change the input and run catalog diff",
            rec.path
        )));
    }
    Ok(text)
}

/// The plan of a change to the state the record already has.
fn unchanged(rec: &Rec, word: &str) -> Plan {
    Plan {
        ops: Vec::new(),
        show: Some(rec.id.clone()),
        notes: vec![format!("already {word}")],
        current: None,
        verb: "status-set",
        args: vec![rec.id.clone(), word.to_owned()],
    }
}

/// What the table and the gates it names say of one change.
struct Ask<'a> {
    edge: (&'a str, &'a str),
    /// The record's bytes the write is computed from.
    text: &'a str,
    note: Option<&'a str>,
    by: Option<&'a str>,
}

/// The answer to one change: taken on the record or not, the gates the
/// edge needs and the receipts that met them.
struct Settled<'a> {
    on_record: bool,
    need: Option<&'a Need>,
    receipts: Vec<String>,
}

/// Law T over law L: the way of the edge, the gates it needs read for this
/// record (only for an edge the table lists), and the kernel's answer; a
/// refusal says why.
fn settle<'a>(
    session: &Session<'_>,
    (rec, s, cwd): (&Rec, &SetStatus, &std::path::Path),
    l: &'a Lifecycle,
    ask: &Ask<'_>,
) -> Result<Settled<'a>> {
    let (from, word) = ask.edge;
    let pair = |list: &[(String, String)]| list.iter().any(|(a, b)| a == from && b == word);
    let way = way_of(
        l.finals.iter().any(|f| f == from),
        false,
        pair(&l.edges),
        pair(&l.past),
    );
    let need = gated::of(l, from, word).filter(|_| way != Way::None);
    let owed = need.map(|n| gated::judge(session, (rec, Some(ask.text.as_bytes())), s, cwd, n));
    let (names, facts) = owed
        .as_ref()
        .map_or((0, &[][..]), |o| (o.facts.len(), &o.facts));
    let noted = ask.note.is_some();
    let on_record = match change(way, pass_named(names, facts, noted, noted)) {
        Passage::Clean if ask.by.is_some() => {
            return Err(KbError::Usage(BY_WITHOUT_NOTE.into()));
        }
        Passage::Clean => false,
        Passage::OnRecord => true,
        Passage::Refused => match &owed {
            Some(o) if !o.unmet.is_empty() && way != Way::Past => {
                return Err(gated::refusal((from, word), &rec.id, o, noted));
            }
            _ => return Err(why_not(l, (from, word), way, noted)),
        },
    };
    let receipts = owed.map(|o| o.receipts).unwrap_or_default();
    Ok(Settled {
        on_record,
        need,
        receipts,
    })
}

/// The plan of one state change, or `None` when the record's kind or
/// relation names no lifecycle (the caller refuses as it always did).
pub fn plan(
    session: &Session<'_>,
    rec: &Rec,
    s: &SetStatus,
    (word, cwd): (&str, &std::path::Path),
) -> Result<Option<Plan>> {
    let Some(v) = session.vocabulary() else {
        return Ok(None);
    };
    let Some((key, life, ns)) = named(v, rec) else {
        return Ok(None);
    };
    let Table::Declared(l) = Table::of(v, &ns, Some(&life)) else {
        return Err(refused(format!(
            "lifecycle {life} is not declared or did not read, so the state of {} cannot be told",
            rec.id
        )));
    };
    let text = unmanaged_text(session, rec)?;
    let from = json_edit::string_of(&text, key)
        .ok_or_else(|| refused(format!("{} has no {key} to change ({})", rec.id, rec.path)))?;
    if from == word {
        return Ok(Some(unchanged(rec, word)));
    }
    admit_state(
        &pending(&rec.kind, &rec.id, Some(word), &rec.extra),
        &Table::Declared(l),
    )?;
    let note = s
        .note
        .as_deref()
        .map(|n| one_line("--note", n))
        .transpose()?;
    let by = s.by.as_deref().map(|b| one_line("--by", b)).transpose()?;
    let ask = Ask {
        edge: (&from, word),
        text: &text,
        note: note.as_deref(),
        by: by.as_deref(),
    };
    let settled = settle(session, (rec, s, cwd), l, &ask)?;
    // A change on the record, or across a gated edge, is kept beside the
    // word; a gated one with the receipts it stood on, so `vocab check
    // --since` can tell it from a hand edit.
    let kept = settled.on_record || !settled.receipts.is_empty();
    let mut fields: Vec<(&str, Val)> = vec![
        ("from", from.clone().into()),
        ("to", word.to_owned().into()),
        ("at", time::stamp(session.now).into()),
    ];
    if settled.on_record {
        fields.push(("note", note.clone().unwrap_or_default().into()));
    }
    fields.extend(by.map(|who| ("by", who.into())));
    if settled.need.is_some() {
        fields.push(("receipts", Val::List(settled.receipts.clone())));
    }
    let beside = kept.then_some(("writfold_change", fields.as_slice()));
    let edited = json_edit::apply(&text, &Change { key, word, beside }).ok_or_else(|| {
        refused(format!(
            "{} cannot be edited in place: {key} must be one string, once, in a JSON object",
            rec.path
        ))
    })?;
    let mut notes = match (&note, settled.on_record) {
        (Some(n), true) => vec![format!("{key}: {from} -> {word} on the record: {n}")],
        _ => Vec::new(),
    };
    notes.extend(settled.need.and_then(gated::spelling));
    Ok(Some(Plan {
        ops: vec![Op::Replace {
            path: rec.path.clone(),
            expected: digest(text.as_bytes()),
            bytes: edited.into_bytes(),
        }],
        show: Some(rec.id.clone()),
        notes,
        current: None,
        verb: "status-set",
        args: vec![rec.id.clone(), word.to_owned()],
    }))
}
