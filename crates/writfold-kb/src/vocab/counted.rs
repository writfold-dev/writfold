//! Counted relations (#284, #1756): `each_from` (target per source) and
//! `each_to` (source per target). `writfold_core::vocab::counted` and
//! `writfold_core::instance::{interpret, interpret_to}` decide; this module
//! gathers the facts from [`super::snapshot`]. Tested IO.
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
use writfold_core::vocab::{Ask, Fit, count_fit, counted};

/// Whether any relation of the vocabulary asks for a count, or may.
pub fn needed(v: &Vocabulary) -> bool {
    !v.relations.whole()
        || v.relations
            .read()
            .any(|r| r.each_from.is_some() || r.each_to.is_some())
}

fn unread(v: &Vocabulary) -> Option<Place> {
    (!v.relations.whole()).then(|| Place {
        name: "counted",
        word: String::new(),
        fit: Fit::Untyped,
        why: format!(
            "what is counted cannot be told: {} did not read",
            v.relations.unread_files(RELATIONS).join(", ")
        ),
        at: super::places::dir(RELATIONS),
    })
}

type Rel<'a> = (&'a Vocabulary, &'a Relation, &'a str);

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

type Traced = (Vec<(String, Vec<String>)>, bool);

/// Direct outgoing live ends of `subject` over `file`'s relation.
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
    let seen = facts
        .ends
        .into_iter()
        .map(|(to, at)| (to, at.into_iter().map(|(path, _)| path).collect()))
        .collect();
    (
        seen,
        facts.whole || applies(here, kind, true) == Fact::Unmet,
    )
}

fn applies((v, rel, ns): Rel<'_>, kind: Option<&str>, outgoing: bool) -> Fact {
    let side = if outgoing { rel.left() } else { rel.right() };
    match (side, kind) {
        (None, _) => Fact::Met,
        (Some(words), Some(k)) => listed_end(v, ns, &words.words, k),
        (Some(_), None) => Fact::Unmet,
    }
}

fn line_of(text: &str, at: u32) -> u32 {
    let before = text.get(..at as usize).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

fn interned(names: &[String]) -> Vec<usize> {
    (0..names.len()).collect()
}

/// The places counted relations (`each_from` and `each_to`) add to an asset.
pub fn places(v: &Vocabulary, rec: &Rec, snap: &Snapshot) -> Vec<Place> {
    let kind = super::places::kind_word(rec).text();
    let per = kind.as_deref().unwrap_or("asset");
    let mut out: Vec<Place> = unread(v).into_iter().collect();
    for file in &v.relations.files {
        let Ok(rel) = &file.value else { continue };
        if let Some(each) = &rel.each_from {
            push_dir_place(
                &mut out,
                (v, file, rel),
                (rec, kind.as_deref(), per),
                (each, true),
                snap,
            );
        }
        if let Some(each) = &rel.each_to {
            push_dir_place(
                &mut out,
                (v, file, rel),
                (rec, kind.as_deref(), per),
                (each, false),
                snap,
            );
        }
    }
    out
}

fn push_dir_place(
    out: &mut Vec<Place>,
    (v, file, rel): (&Vocabulary, &Parsed<Relation>, &Relation),
    (rec, kind, per): (&Rec, Option<&str>, &str),
    (each, outgoing): (&crate::defs::Spanned<EachFrom>, bool),
    snap: &Snapshot,
) {
    let here: Rel<'_> = (v, rel, &file.ns);
    let ty = file.qname();
    let takes = applies(here, kind, outgoing);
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
        return;
    }
    let facts = if outgoing {
        snap.facts(&rec.id, &ty, Some(ask_of(each.value)), &closes(here))
    } else {
        snap.facts_to(&rec.id, &ty, Some(ask_of(each.value)), &closes(here))
    };
    let seen: Vec<&str> = facts.ends.iter().map(|(end, _)| end.as_str()).collect();
    let count_fact = match facts.count {
        Fit::Fits => Fact::Met,
        Fit::Misfit => Fact::Unmet,
        Fit::Untyped | Fit::Free => Fact::Unknown,
    };
    let fit = count_fit(takes, count_fact);
    let dir_word = if outgoing { "" } else { " source" };
    let label = format!(
        "{ty} takes {}{dir_word} per {per}; {}",
        phrase(each.value),
        rec.id
    );
    let why = match (fit, seen.len()) {
        (Fit::Untyped, _) => {
            format!("{label} cannot be told: a record file did not read or an end does not resolve")
        }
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

/// A record's row, judged with the counts (`context`, never plain `find`).
pub fn row(session: &Session<'_>, rec: &Rec) -> Row {
    let judged = session.vocabulary().map(|v| {
        let snap = (rec.kind == "asset" && needed(v)).then(|| session.snapshot());
        super::places::judge_with(v, &session.conn, rec, snap)
    });
    super::row::record_row_with(session, rec, judged.as_ref())
}

/// Why `record link TYPE --from F --to T` would make an excess, or `None`.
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
    let here: Rel<'_> = (v, hit.decl, hit.ns);
    if closes(here).live(status) != Fact::Met {
        return None;
    }
    let resolved_from = resolve_end(session, from);
    if let Some(each) = hit.each_from.as_ref().filter(|e| e.value != EachFrom::Some)
        && let Some(msg) = check_excess(session, here, (&hit, ty, each), (&resolved_from, to, true))
    {
        return Some(msg);
    }
    if let Some(each) = hit.each_to.as_ref().filter(|e| e.value != EachFrom::Some) {
        let resolved_to = resolve_end(session, to);
        return check_excess(
            session,
            here,
            (&hit, ty, each),
            (&resolved_to, &resolved_from, false),
        );
    }
    None
}

fn resolve_end(session: &Session<'_>, raw: &str) -> String {
    match link_end::resolve(&session.conn, raw) {
        Ok(From::One(id)) => id,
        _ => raw.to_owned(),
    }
}

fn check_excess(
    session: &Session<'_>,
    here: Rel<'_>,
    (hit, ty, each): (
        &super::places::Hit<'_, Relation>,
        &str,
        &crate::defs::Spanned<EachFrom>,
    ),
    (subject, peer, outgoing): (&str, &str, bool),
) -> Option<String> {
    let kind = end_kind(&session.conn, subject).ok();
    if applies(here, kind.as_deref(), outgoing) != Fact::Met {
        return None;
    }
    let snap = session.snapshot();
    let facts = if outgoing {
        snap.facts(subject, ty, None, &closes(here))
    } else {
        snap.facts_to(subject, ty, None, &closes(here))
    };
    let mut seen: Vec<String> = facts.ends.into_iter().map(|(end, _)| end).collect();
    if seen.iter().any(|e| e == peer) {
        return None;
    }
    let had = seen.join(", ");
    seen.push(peer.to_owned());
    if counted(ask_of(each.value), false, &interned(&seen)) != Fact::Unmet {
        return None;
    }
    let at = Decl {
        path: hit.at.path.clone(),
        line: line_of(hit.text, each.span.start),
    };
    let per = kind.as_deref().unwrap_or("asset");
    let dir_word = if outgoing { "" } else { " source" };
    Some(format!(
        "{ty} takes {}{dir_word} per {per}; {subject} already has {had}, so linking {peer} would make {} ({})",
        phrase(each.value),
        seen.len(),
        super::admit::shown(&at)
    ))
}
