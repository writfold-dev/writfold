//! The faults of the proved checker (`writfold_core::ontology::check`,
//! #336) as diagnostics: each at the place its declaration wrote it,
//! with the message the sema passes gave it before the checker was
//! proved. A fault about a name whose file did not read is not reported
//! again (the reader reported the file); a broken chain is reported once,
//! as the loop, in the file of its first name ([`super::sema_kind`]); a
//! lifecycle conflict once per kind, against the nearest kind above it.
//! A fault the readers refuse a file for before the checker sees it (a
//! state twice, an edge out of a final state) still has a message here,
//! so no fault is dropped. Tested IO.
use super::sema::{Ent, Input, ambiguous, undefined};
use super::wf::{Failed, Normal};
use super::{FieldDecl, Kind, Lifecycle, Relation};
use crate::defs::Sink;
use writfold_core::ontology::Fault;
use writfold_sources::diag::{Severity, Span};

/// The checker's answer about one vocabulary.
pub struct Cx<'c, 'i, 'a> {
    pub n: &'c Normal,
    pub faults: &'c [Fault],
    pub input: &'i Input<'a>,
}

impl Cx<'_, '_, '_> {
    pub fn has(&self, f: Fault) -> bool {
        self.faults.binary_search(&f).is_ok()
    }

    /// The kinds named `a` that kind `k` conflicts with.
    pub fn conflicts(&self, k: usize) -> Vec<usize> {
        let of = |f: &Fault| match f {
            Fault::LifeConflict(x, a) if *x == k => Some(*a),
            _ => None,
        };
        self.faults.iter().filter_map(of).collect()
    }

    fn word(&self, id: usize) -> &str {
        self.n.text.get(id).map_or("", String::as_str)
    }
}

/// A reference that names no declaration: undefined, or ambiguous; not
/// reported when it names a file that did not read.
fn reference(
    s: &mut Sink<'_>,
    cx: &Cx<'_, '_, '_>,
    (id, span): (usize, Option<Span>),
    (what, name, dir): (&str, &str, &str),
    (from, known): (&str, &[&str]),
) {
    if cx.n.unread.contains(&id) {
        return;
    }
    match cx.n.failed.get(&id) {
        Some(Failed::Many(all)) => {
            let listed: Vec<&str> = all.iter().map(String::as_str).collect();
            ambiguous(s, span, (what, name), &listed);
        }
        _ => undefined(s, span, (what, name, dir), (from, known)),
    }
}

/// The faults of one kind, but for its lifecycle conflict, which
/// [`super::sema_kind`] says with its chain.
pub fn kind(s: &mut Sink<'_>, cx: &Cx<'_, '_, '_>, at: usize, e: &Ent<'_, Kind>) {
    let Some(k) = cx.n.vocab.kinds.get(at) else {
        return;
    };
    let lives = cx.input.names.lifecycle_choices();
    if let (Some(l), Some(name)) = (k.lifecycle, &e.decl.lifecycle)
        && cx.has(Fault::KindLifeUndeclared(k.name, l))
    {
        let what = ("lifecycle", name.as_str(), super::LIFECYCLES);
        reference(s, cx, (l, e.decl.lifecycle_at), what, (e.ns(), &lives));
    }
    let known: Vec<&str> = (cx.input.names.kind_choices().into_iter())
        .filter(|q| *q != e.qname)
        .collect();
    if let (Some(p), Some(parent)) = (k.parent, e.decl.is_a.first())
        && cx.has(Fault::ParentUndeclared(k.name, p))
    {
        let what = ("kind", parent.value.as_str(), super::KINDS);
        reference(s, cx, (p, Some(parent.span)), what, (e.ns(), &known));
    }
    for parent in e.decl.is_a.iter().skip(1) {
        match cx.input.names.kind(e.ns(), &parent.value) {
            super::names::Found::One(_) | super::names::Found::Unlisted => {}
            super::names::Found::Missing => {
                let what = ("kind", parent.value.as_str(), super::KINDS);
                undefined(s, Some(parent.span), what, (e.ns(), &known));
            }
            super::names::Found::Many(all) => {
                let all_names = cx.input.names.kind_choices();
                let listed: Vec<&str> = all
                    .iter()
                    .filter_map(|i| all_names.get(*i).copied())
                    .collect();
                ambiguous(s, Some(parent.span), ("kind", &parent.value), &listed);
            }
        }
    }
    super::sema_graph::check_cycle(s, e, cx.input);
    for (f, g) in e.decl.fields.iter().zip(&k.fields) {
        if cx.has(Fault::BoundsInverted(k.name, g.key)) {
            inverted(s, f);
        }
    }
    let mine = |f: &&Fault| match f {
        Fault::KindTwice(x) | Fault::KeyTwice(x, _) | Fault::EnumEmpty(x, _) => *x == k.name,
        Fault::EnumTwice(x, _, _) => *x == k.name,
        _ => false,
    };
    for f in cx.faults.iter().filter(mine) {
        file_fault(s, cx, *f);
    }
}

/// `minimum` above `maximum` in one field.
fn inverted(s: &mut Sink<'_>, f: &FieldDecl) {
    let (Some(low), Some(high)) = (&f.minimum, &f.maximum) else {
        return;
    };
    let key = &f.key.value;
    let line = s.at(high.span).line;
    let why = format!(
        "`minimum` {} is above `maximum` {} in field `{key}`",
        low.value, high.value
    );
    let d = s.push(Severity::Error, "value.conflict", Some(low.span), why);
    d.label = "above the maximum".into();
    d.help = Some(format!(
        "write a `minimum` of at most {}, or raise `maximum`",
        high.value
    ));
    d.notes.push(format!("`maximum` is on line {line}"));
}

/// The faults of one relation.
pub fn relation(s: &mut Sink<'_>, cx: &Cx<'_, '_, '_>, at: usize, e: &Ent<'_, Relation>) {
    let Some(r) = cx.n.vocab.relations.get(at) else {
        return;
    };
    let lives = cx.input.names.lifecycle_choices();
    if let (Some(l), Some(name)) = (r.lifecycle, &e.decl.lifecycle)
        && cx.has(Fault::RelationLifeUndeclared(r.name, l))
    {
        let what = ("lifecycle", name.as_str(), super::LIFECYCLES);
        reference(s, cx, (l, e.decl.lifecycle_at), what, (e.ns(), &lives));
    }
    let known = cx.input.names.kind_choices();
    let sides = [(&e.decl.from, &r.src), (&e.decl.to, &r.dst)];
    for (words, ids) in sides {
        let (Some(words), Some(ids)) = (words, ids) else {
            continue;
        };
        let each = words.words.iter().zip(&words.spans).zip(ids);
        for ((word, span), id) in each {
            if cx.has(Fault::EndUndeclared(r.name, *id)) {
                let what = ("kind", word.as_str(), super::KINDS);
                reference(s, cx, (*id, Some(*span)), what, (e.ns(), &known));
            }
        }
    }
    let paired = e.decl.pairs.iter().flat_map(|p| [&p.left, &p.right]);
    for words in paired {
        for (word, span) in words.words.iter().zip(&words.spans) {
            let Some(id) = cx.n.failed_id((e.ns(), word)) else {
                continue;
            };
            if cx.has(Fault::EndUndeclared(r.name, id)) {
                let what = ("kind", word.as_str(), super::KINDS);
                reference(s, cx, (id, Some(*span)), what, (e.ns(), &known));
            }
        }
    }
    let mine = |f: &&Fault| match f {
        Fault::RelationTwice(x) | Fault::EndEmpty(x) | Fault::EndTwice(x, _) => *x == r.name,
        _ => false,
    };
    for f in cx.faults.iter().filter(mine) {
        file_fault(s, cx, *f);
    }
}

/// The faults of one lifecycle: a `[needs]` key that is no edge, at the
/// key; any other at the file.
pub fn lifecycle(s: &mut Sink<'_>, cx: &Cx<'_, '_, '_>, at: usize, e: &Ent<'_, Lifecycle>) {
    let Some(l) = cx.n.vocab.lifecycles.get(at) else {
        return;
    };
    let not_edge = |a: &str, b: &str| match (cx.n.get(a), cx.n.get(b)) {
        (Some(a), Some(b)) => cx.has(Fault::NeedsNotEdge(l.name, a, b)),
        _ => false,
    };
    super::sema_life::needs(s, e.decl, &not_edge);
    let mine = |f: &&Fault| match f {
        Fault::NeedsNotEdge(..) => false,
        Fault::LifecycleTwice(x) | Fault::StatesEmpty(x) => *x == l.name,
        Fault::StateTwice(x, _) | Fault::EdgeSelf(x, _) => *x == l.name,
        Fault::FinalUndeclared(x, _) | Fault::FinalTwice(x, _) => *x == l.name,
        Fault::EdgeUndeclared(x, _, _) | Fault::EdgeFromFinal(x, _, _) => *x == l.name,
        Fault::EdgeTwice(x, _, _) => *x == l.name,
        _ => false,
    };
    for f in cx.faults.iter().filter(mine) {
        file_fault(s, cx, *f);
    }
}

/// A fault the readers refuse a file for before the checker sees it, said
/// of the file as a whole, with the code the reader gives it.
fn file_fault(s: &mut Sink<'_>, cx: &Cx<'_, '_, '_>, f: Fault) {
    let w = |id: usize| cx.word(id).to_owned();
    let edge = |a: usize, b: usize| format!("{} -> {}", w(a), w(b));
    let (code, why) = match f {
        Fault::KindTwice(n) => ("value.twice", format!("kind {:?} is declared twice", w(n))),
        Fault::RelationTwice(n) => (
            "value.twice",
            format!("relation {:?} is declared twice", w(n)),
        ),
        Fault::LifecycleTwice(n) => (
            "value.twice",
            format!("lifecycle {:?} is declared twice", w(n)),
        ),
        Fault::EndEmpty(_) => ("key.range", "`from` or `to` is empty".to_owned()),
        Fault::EndTwice(_, n) => (
            "value.twice",
            format!("{:?} is in `from` or `to` twice", w(n)),
        ),
        Fault::KeyTwice(_, key) => ("key.twice", format!("field `{}` is declared twice", w(key))),
        Fault::EnumEmpty(_, key) => (
            "key.range",
            format!("`enum` of field `{}` is empty", w(key)),
        ),
        Fault::EnumTwice(_, _, x) => ("value.twice", format!("{:?} is in `enum` twice", w(x))),
        Fault::StatesEmpty(_) => ("key.range", "`states` is empty".to_owned()),
        Fault::StateTwice(_, x) => (
            "value.twice",
            format!("state {:?} is in `states` twice", w(x)),
        ),
        Fault::EdgeUndeclared(_, a, b) => (
            "ref.undefined",
            format!("edge {:?} names a state not in `states`", edge(a, b)),
        ),
        Fault::EdgeSelf(_, x) => (
            "value.form",
            format!("edge {:?} names the same state twice", edge(x, x)),
        ),
        Fault::EdgeFromFinal(_, a, b) => (
            "value.conflict",
            format!("edge {:?} leaves {:?}, which is final", edge(a, b), w(a)),
        ),
        Fault::EdgeTwice(_, a, b) => (
            "value.twice",
            format!("edge {:?} is listed twice", edge(a, b)),
        ),
        Fault::FinalUndeclared(_, x) => (
            "ref.undefined",
            format!("final state {:?} is not in `states`", w(x)),
        ),
        Fault::FinalTwice(_, x) => (
            "value.twice",
            format!("state {:?} is in `final` twice", w(x)),
        ),
        _ => return,
    };
    s.push(Severity::Error, code, None, why);
}
