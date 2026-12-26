//! The write sites of law V (#277, #278): a record about to be written
//! is judged as a read would judge it, and [`writfold_core::vocab::admits`]
//! decides whether it is written. A free or fitting record is written; a
//! misfit and one that cannot be told are refused (exit 3), naming the
//! declaration. With no vocabulary every write is admitted
//! (`silent_admits_all`). The words offered for a state are read here
//! too. Tested IO: the decision is the kernel's.
use super::places::{self, Judged, Owner, Place, end_kind, owner};
use super::places_rel::{Table, state};
use super::{Decl, Vocabulary};
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::session::Session;
use crate::vocab::chain::Taken;
use crate::write::record::LINK_TYPES;
use rusqlite::Connection;
use writfold_core::vocab::{Fit, admits, all};

/// A record that is not yet written, as the index would hold it: its JSON
/// is the `extra`, its state word the `status`.
pub fn pending(kind: &str, id: &str, status: Option<&str>, json: &str) -> Rec {
    Rec {
        id: id.to_owned(),
        kind: kind.to_owned(),
        path: String::new(),
        line: 0,
        title: None,
        status: status.map(str::to_owned),
        project: None,
        created: None,
        updated: None,
        summary: None,
        extra: json.to_owned(),
    }
}

/// Why a write is refused, or `None` when it is admitted (or nothing is
/// declared).
pub fn refusal_of(session: &Session<'_>, rec: &Rec) -> Option<String> {
    let v = session.vocabulary()?;
    let judged = places::judge(v, &session.conn, rec);
    (!admits(&judged.fit)).then(|| refusal(v, &session.conn, &judged))
}

/// Refuse a write whose places do not fit the vocabulary.
pub fn admit(session: &Session<'_>, rec: &Rec) -> Result<()> {
    match refusal_of(session, rec) {
        Some(why) => Err(KbError::Refused(why)),
        None => Ok(()),
    }
}

/// Why a catalog's wanted asset row does not fit, or `None`: the row's
/// kind, required keys and state word, judged as a written asset is.
pub fn row_refusal(session: &Session<'_>, id: &str, json: &str) -> Option<String> {
    let state = serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("lifecycle")?.as_str().map(str::to_owned));
    refusal_of(session, &pending("asset", id, state.as_deref(), json))
}

/// Whether one state word is admitted by `table`'s lifecycle: the state
/// place alone, so a record that misfits elsewhere can still change state.
pub fn admit_state(rec: &Rec, table: &Table<'_>) -> Result<()> {
    let Some(place) = state(rec, table) else {
        return Ok(());
    };
    if admits(&all(&[place.fit])) {
        Ok(())
    } else {
        Err(KbError::Refused(format!(
            "{} ({})",
            place.why,
            shown(&place.at)
        )))
    }
}

pub fn shown(at: &Decl) -> String {
    match at.line {
        0 => at.path.clone(),
        n => format!("{}:{n}", at.path),
    }
}

/// The text of a refusal: the first place that is a misfit, else the
/// first that cannot be told, and the declaration it cites.
fn refusal(v: &Vocabulary, conn: &Connection, judged: &Judged) -> String {
    let bad = |fit: Fit| judged.places.iter().find(|p| p.fit == fit);
    let Some(place) = bad(Fit::Misfit).or_else(|| bad(Fit::Untyped)) else {
        return "the record does not fit the vocabulary".to_owned();
    };
    let at = shown(&place.at);
    match (place.name, place.fit) {
        ("kind", Fit::Misfit) => format!(
            "{}; add {}/{}.toml or use a declared kind",
            place.why,
            super::KINDS,
            place.word
        ),
        ("from" | "to", Fit::Misfit) => {
            let said = end_text(v, conn, judged, place).unwrap_or_else(|| place.why.clone());
            format!("{said} ({at})")
        }
        _ => format!("{} ({at})", place.why),
    }
}

/// `hosts takes from = cluster, and harbor-db is a database`.
fn end_text(v: &Vocabulary, conn: &Connection, judged: &Judged, end: &Place) -> Option<String> {
    let ty = &judged.places.iter().find(|p| p.name == "type")?.word;
    let Owner::Read(rel) = owner(&v.relations, "", ty) else {
        return None;
    };
    let words = if end.name == "from" {
        &rel.from
    } else {
        &rel.to
    };
    let kind = end_kind(conn, &end.word).ok()?;
    let list = words.as_ref()?.words.join(", ");
    Some(format!(
        "{ty} takes {} = {list}, and {} is a {kind}",
        end.name, end.word
    ))
}

/// The types `record link` takes: the built-in ten and the declared
/// relations.
pub fn link_types(session: &Session<'_>) -> Vec<String> {
    let mut types: Vec<String> = LINK_TYPES.iter().map(|t| (*t).to_owned()).collect();
    if let Some(v) = session.vocabulary() {
        // A file that did not read still names its type: the kernel then
        // says it cannot be told, rather than the list refusing it.
        for file in &v.relations.files {
            let name = file.qname();
            if !types.contains(&name) {
                types.push(name);
            }
        }
    }
    types
}

/// The states of the lifecycle a relation names, when it names one that
/// read.
pub fn link_states(session: &Session<'_>, ty: &str) -> Option<Vec<String>> {
    let v = session.vocabulary()?;
    let Owner::Read(rel) = owner(&v.relations, "", ty) else {
        return None;
    };
    declared(v, rel.ns, rel.lifecycle.as_deref())
}

/// The states of the lifecycle a kind names, when it names one that read.
pub fn kind_states(session: &Session<'_>, kind: &str) -> Option<Vec<String>> {
    let v = session.vocabulary()?;
    let Owner::Read(k) = owner(&v.kinds, "", kind) else {
        return None;
    };
    let Taken::Named(name, ns) = v.lifecycle_of(k.index) else {
        return None;
    };
    declared(v, ns, Some(name))
}

fn declared(v: &Vocabulary, ns: &str, named: Option<&str>) -> Option<Vec<String>> {
    match Table::of(v, ns, named) {
        Table::Declared(l) => Some(l.states.clone()),
        _ => None,
    }
}
