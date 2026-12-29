//! Counted relations (#284): a relation file's `each_from` asks each asset
//! of its `from` kinds (a subkind counts, through `is_a`) for one, some
//! or at most one end. The ends of a subject are the distinct resolved
//! targets of its live relationship records of that type: a link whose
//! status is a built-in closed word, or a final state of the relation's
//! lifecycle, is not an end ([`super::live`], the liveness `out:` and
//! `in:` read too, #340); a link's `from` names the record
//! [`super::link_end`] resolves it to, as `out:` and `in:` read it (#343).
//! [`writfold_core::vocab::counted`] decides; this finds the ends (tested
//! IO). Judged by `kb vocab check`, `kb context` and the `fit:` atom of
//! `find --where` (never on plain `find` rows) and refused at `record link`
//! on an excess. Since #357 the ends, `out:R` and the counted place are
//! [`writfold_core::instance::interpret`]'s answer over the one snapshot
//! ([`super::snapshot`]), which `find --where` reads too.
use super::RELATIONS;
use super::link_end::{self, From};
use super::live::Closes;
use super::places::{Owner, Place, end_kind, owner};
use super::places_rel::{Table, listed_end};
use super::snapshot::Snapshot;
use super::{Decl, EachFrom, Parsed, Relation, Vocabulary};
use crate::emit::Row;
use crate::index::query::Rec;
use crate::session::Session;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Ask, count_fit, counted};

/// Whether any relation of the vocabulary asks for a count, or may: one
/// whose file did not read is not known to ask nothing.
pub fn needed(v: &Vocabulary) -> bool {
    !v.relations.whole() || v.relations.read().any(|r| r.each_from.is_some())
}

/// The place of the relations that did not read: what they count, and of
/// which kinds, cannot be told, so no asset is told to fit (#1659).
fn unread(v: &Vocabulary) -> Option<Place> {
    (!v.relations.whole()).then(|| Place {
        name: "counted",
        word: String::new(),
        fit: writfold_core::vocab::Fit::Untyped,
        why: format!(
            "what is counted cannot be told: {} did not read",
            v.relations.unread_files(RELATIONS).join(", ")
        ),
        at: super::places::dir(RELATIONS),
    })
}

/// The relation declaration a count is read from: the vocabulary, the
/// relation and the namespace of its file.
type Rel<'a> = (&'a Vocabulary, &'a Relation, &'a str);

/// What ends a link of the relation: its lifecycle's final states.
fn closes((v, rel, ns): Rel<'_>) -> Closes {
    Closes::of(&Table::of(v, ns, rel.lifecycle.as_deref()))
}

fn ask_of(each: EachFrom) -> Ask {
    match each {
        EachFrom::One => Ask::One,
        EachFrom::Some => Ask::Some,
        EachFrom::AtMostOne => Ask::AtMostOne,
    }
}

fn phrase(each: EachFrom) -> &'static str {
    match each {
        EachFrom::One => "one",
        EachFrom::Some => "at least one",
        EachFrom::AtMostOne => "at most one",
    }
}

/// The ends of a subject over one relation, each with the files of the
/// links that name it, and whether they are the whole of it.
type Traced = (Vec<(String, Vec<String>)>, bool);

/// The direct edges of a record (#330): the live ends of
/// `subject` (of kind `kind`) over the counted relation of `file`, as the
/// count reads them, each with the files of its links; and whether the
/// count is told (always, when the relation does not count the subject).
pub fn live(
    v: &Vocabulary,
    file: &Parsed<Relation>,
    snap: &Snapshot,
    (subject, kind): (&str, Option<&str>),
) -> Traced {
    let Ok(rel) = &file.value else {
        return (Vec::new(), false);
    };
    let here: Rel<'_> = (v, rel, &file.ns);
    let facts = snap.facts(subject, &file.qname(), None, &closes(here));
    let seen = (facts.ends.into_iter())
        .map(|(to, at)| (to, at.into_iter().map(|(path, _)| path).collect()))
        .collect();
    (seen, facts.whole || applies(here, kind) == Fact::Unmet)
}

/// Whether an asset of kind `kind` is one the relation's `from` takes.
fn applies((v, rel, ns): Rel<'_>, kind: Option<&str>) -> Fact {
    match (rel.left(), kind) {
        (None, _) => Fact::Met,
        (Some(words), Some(k)) => listed_end(v, ns, &words.words, k),
        (Some(_), None) => Fact::Unmet,
    }
}

fn line_of(text: &str, at: u32) -> u32 {
    let before = text.get(..at as usize).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

/// The kernel's ids for distinct names: their positions.
fn interned(names: &[String]) -> Vec<usize> {
    (0..names.len()).collect()
}

/// The places a counted relation adds to an asset: the counted place of
/// [`Snapshot::facts`], the answer `out:R` reads too.
pub fn places(v: &Vocabulary, rec: &Rec, snap: &Snapshot) -> Vec<Place> {
    let kind = super::places::kind_word(rec).text();
    let per = kind.as_deref().unwrap_or("asset");
    let mut out: Vec<Place> = unread(v).into_iter().collect();
    for file in &v.relations.files {
        let Ok(rel) = &file.value else { continue };
        let Some(each) = &rel.each_from else { continue };
        let here: Rel<'_> = (v, rel, &file.ns);
        let ty = file.qname();
        let takes = applies(here, kind.as_deref());
        if takes == Fact::Unknown && !v.kinds.whole() {
            out.push(Place {
                name: "counted",
                word: ty.clone(),
                fit: count_fit(takes, Fact::Unknown),
                why: format!(
                    "whether {ty} counts {} cannot be told: a kind did not read",
                    rec.id
                ),
                at: rel.at.clone(),
            });
        }
        if takes != Fact::Met {
            continue;
        }
        let facts = snap.facts(&rec.id, &ty, Some(ask_of(each.value)), &closes(here));
        let seen: Vec<&str> = facts.ends.iter().map(|(to, _)| to.as_str()).collect();
        let count_fact = match facts.count {
            writfold_core::vocab::Fit::Fits => Fact::Met,
            writfold_core::vocab::Fit::Misfit => Fact::Unmet,
            writfold_core::vocab::Fit::Untyped | writfold_core::vocab::Fit::Free => Fact::Unknown,
        };
        let fit = count_fit(takes, count_fact);
        let label = format!("{ty} takes {} per {per}; {}", phrase(each.value), rec.id);
        let why = match (fit, seen.len()) {
            (writfold_core::vocab::Fit::Untyped, _) => format!(
                "{label} cannot be told: a record file did not read or an end does not resolve"
            ),
            (_, 0) => format!("{label} has none"),
            (_, n) => format!("{label} has {n}: {}", seen.join(", ")),
        };
        out.push(Place {
            name: "counted",
            word: ty,
            fit,
            why,
            at: Decl {
                path: rel.at.path.clone(),
                line: line_of(&file.text, each.span.start),
            },
        });
    }
    out
}

/// A record's row, judged with the counts: for the verbs that read one
/// record in full (`context`), never plain `find`.
pub fn row(session: &Session<'_>, rec: &Rec) -> Row {
    let judged = session.vocabulary().map(|v| {
        let snap = (rec.kind == "asset" && needed(v)).then(|| session.snapshot());
        super::places::judge_with(v, &session.conn, rec, snap)
    });
    super::row::record_row_with(session, rec, judged.as_ref())
}

/// Why `record link TYPE --from F --to T` would make an excess, or `None`.
/// Only an excess is a witness: a missing end is never refused here.
pub fn refusal(
    session: &Session<'_>,
    ty: &str,
    (from, to): (&str, &str),
    status: &str,
) -> Option<String> {
    let v = session.vocabulary()?;
    let Owner::Read(hit) = owner(&v.relations, "", ty) else {
        return None;
    };
    let each = hit.each_from.as_ref()?;
    if each.value == EachFrom::Some {
        return None;
    }
    let here: Rel<'_> = (v, hit.decl, hit.ns);
    // The link will count for the record its `from` names (#343).
    let from = match link_end::resolve(&session.conn, from) {
        Ok(From::One(id)) => id,
        _ => from.to_owned(),
    };
    let from = from.as_str();
    let kind = end_kind(&session.conn, from).ok();
    if applies(here, kind.as_deref()) != Fact::Met {
        return None;
    }
    if closes(here).live(status) != Fact::Met {
        return None;
    }
    let facts = session.snapshot().facts(from, ty, None, &closes(here));
    let mut seen: Vec<String> = facts.ends.into_iter().map(|(end, _)| end).collect();
    if seen.iter().any(|e| e == to) {
        return None;
    }
    let had = seen.join(", ");
    seen.push(to.to_owned());
    if counted(ask_of(each.value), false, &interned(&seen)) != Fact::Unmet {
        return None;
    }
    let at = Decl {
        path: hit.at.path.clone(),
        line: line_of(hit.text, each.span.start),
    };
    let per = kind.as_deref().unwrap_or("asset");
    Some(format!(
        "{ty} takes {} per {per}; {from} already has {had}, so linking {to} would make {} ({})",
        phrase(each.value),
        seen.len(),
        super::admit::shown(&at)
    ))
}
