//! What each atom of a `--where` expression says of one asset record, as
//! the kernel's three-valued [`Fact`]: a value is compared by
//! `query::holds` (no coercion, an unread value is unknown), a negation
//! by `query::negate` (a doubt stays a doubt), a clause list by
//! `query::matched`. A subkind is `vocab::is_a`. `out:` and `in:` read a
//! link as the count does (`vocab::live`, its `from` through `vocab::link_end`,
//! #343), `has:` a key as `required` does
//! (`vocab::present`) and `fit:` the fit `kb vocab check` prints, counted
//! relations included (`vocab::fit_is`; #340, `Calculus/Where.lean`). A
//! link absent from the index is "none" only when every file read, every
//! link's liveness was told and every live end resolved (`search`).
//! `out:R` and `fit:` read the one snapshot `kb vocab check` reads
//! (`writfold_core::instance::interpret`, #357); a target that is another
//! name of two records is a doubt, never a silent miss (#380,
//! `Calculus.Instance.overTarget`). Tested IO: the SQL, and handing raw
//! JSON to the kernel.
use super::expr::{Atom, Clause, Literal};
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::vocab::Vocabulary;
use crate::vocab::link_end;
use crate::vocab::live::{self, Closes};
use crate::vocab::names::Found;
use crate::vocab::places::{Owner, judge_with, owner};
use crate::vocab::places_kind::{seen, typed_keys};
use crate::vocab::snapshot::Snapshot;
use serde_json::Value;
use std::collections::BTreeMap;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::query::{Lit, holds, matched, negate};
use writfold_core::vocab::{Fit, Seen, fit_is, is_a};

/// What a clause needs resolved once, before any record is judged.
enum Prep {
    Nothing,
    /// `is:`: the kinds that are the named one.
    Kinds(Vec<bool>),
    /// `out:` or `in:`: the records a target names, and what ends a link
    /// of the relation.
    Link(Target, Closes),
}

/// The records a query's written target names (law R).
enum Target {
    /// No target: any end.
    Any,
    /// One record, or text no record answers to, matched as written.
    One(String),
    /// Another name of two or more records: never a choice.
    Many(Vec<String>),
}

pub struct Evaluator<'s, 'a> {
    session: &'s Session<'a>,
    vocab: Option<&'s Vocabulary>,
    clauses: &'s [Clause],
    prep: Vec<Prep>,
    /// Every file read and the index is current: "none" may be said.
    whole: bool,
    /// `(source, relation)` of a reference no edge resolved, with its
    /// status: a link out that exists and whose end is not a record here.
    unresolved: BTreeMap<(String, String), Vec<String>>,
    /// The asset and relationship records, read once (#357).
    snap: &'s Snapshot,
}

fn known(fact: bool) -> Fact {
    search(true, fact)
}

impl<'s, 'a> Evaluator<'s, 'a> {
    pub fn new(session: &'s Session<'a>, clauses: &'s [Clause], whole: bool) -> Result<Self> {
        let vocab = session.vocabulary();
        let mut prep = Vec::new();
        for clause in clauses {
            prep.push(match (&clause.atom, vocab) {
                (Atom::Is(name), Some(v)) => {
                    let mut flags = vec![false; v.up().len()];
                    if let Found::One(at) = v.kinds.find("", name)
                        && let Some(flag) = flags.get_mut(at)
                    {
                        *flag = true;
                    }
                    Prep::Kinds(flags)
                }
                (Atom::Out(rel, end) | Atom::In(rel, end), _) => {
                    let end = match end.as_deref() {
                        Some(e) => end_id(session, e)?,
                        None => Target::Any,
                    };
                    Prep::Link(end, Closes::named(vocab, rel))
                }
                _ => Prep::Nothing,
            });
        }
        let unresolved = match clauses.iter().any(|c| matches!(c.atom, Atom::Out(..))) {
            true => link_end::unresolved(&session.conn)?,
            false => BTreeMap::new(),
        };
        Ok(Self {
            session,
            vocab,
            clauses,
            prep,
            whole,
            unresolved,
            snap: session.snapshot(),
        })
    }

    /// Whether the record matches, and the lines that say why.
    pub fn judge(&self, rec: &Rec) -> Result<(Fact, Vec<More>)> {
        let raw: Option<Value> = serde_json::from_str(&rec.extra).ok();
        let mut facts = Vec::new();
        let mut vias = Vec::new();
        for (at, clause) in self.clauses.iter().enumerate() {
            let (fact, via) = self.atom(at, clause, rec, raw.as_ref())?;
            let fact = if clause.not { negate(fact) } else { fact };
            facts.push(fact);
            if !clause.not {
                vias.extend(via);
            }
            if fact == Fact::Unmet {
                break;
            }
        }
        let fact = matched(&facts);
        Ok((fact, if fact == Fact::Met { vias } else { Vec::new() }))
    }

    fn atom(
        &self,
        at: usize,
        clause: &Clause,
        rec: &Rec,
        raw: Option<&Value>,
    ) -> Result<(Fact, Option<More>)> {
        let plain = |fact| Ok((fact, None));
        match &clause.atom {
            Atom::Is(name) => Ok(self.is(at, rec, name)),
            Atom::Kind(name) => plain(known(rec.field("kind").as_deref() == Some(name))),
            Atom::State(list) => {
                plain(known(rec.status.as_ref().is_some_and(|s| list.contains(s))))
            }
            Atom::Out(rel, _) => self.link(at, rec, (true, rel)),
            Atom::In(rel, _) => self.link(at, rec, (false, rel)),
            Atom::Has(key) => plain(self.has(rec, raw, key)),
            Atom::Field(key, op, lit) => {
                let value = raw.map(|r| r.get(key));
                let seen = match value {
                    None => Seen::Unread,
                    Some(None) => Seen::Null,
                    Some(Some(v)) => seen(v),
                };
                let text = value.flatten().and_then(Value::as_str);
                let (lit, same) = match lit {
                    Literal::Int(n) => (Lit::Int(*n), false),
                    Literal::Text(t) => (Lit::Text, text == Some(t.as_str())),
                };
                plain(holds(&seen, *op, &lit, same))
            }
            Atom::Fit(word) => plain(self.fit(rec, word)),
        }
    }

    /// `is:`: the record's authored kind, or a kind above it, is the one
    /// named. A kind no file declares is not it, once every kind file
    /// read; one that did not read is unknown.
    fn is(&self, at: usize, rec: &Rec, name: &str) -> (Fact, Option<More>) {
        let (Some(v), Some(Prep::Kinds(flags))) = (self.vocab, self.prep.get(at)) else {
            return (Fact::Unknown, None);
        };
        let Some(authored) = rec.field("kind") else {
            return (Fact::Unmet, None);
        };
        match owner(&v.kinds, "", &authored) {
            Owner::Read(hit) => {
                let fact = is_a(v.up(), flags, hit.index);
                let text = match authored == name {
                    true => format!("kind {name}"),
                    false => format!("{authored} is a {name}"),
                };
                let at = &hit.decl.at;
                let via = More {
                    label: "via",
                    text,
                    path: Some(at.path.clone()),
                    line: Some(at.line).filter(|n| *n > 0),
                    ..More::default()
                };
                (fact, (fact == Fact::Met).then_some(via))
            }
            Owner::Unread => (Fact::Unknown, None),
            Owner::Absent => (Fact::Unmet, None),
        }
    }

    /// A matched record's row, judged with its counts as every row is
    /// (#382), so the row says the fit it matched on.
    pub fn row(&self, rec: &Rec) -> Row {
        crate::vocab::row::record_row(self.session, rec)
    }

    /// `fit:`: the record's fit as `kb vocab check` judges it, counted
    /// relations included (`Calculus.Instance.fit_atom_eq_fit`).
    fn fit(&self, rec: &Rec, word: &str) -> Fact {
        let Some(v) = self.vocab else {
            return Fact::Unknown;
        };
        let fit = judge_with(v, &self.session.conn, rec, Some(self.snap)).fit;
        let word = match word {
            "fits" => Fit::Fits,
            "misfit" => Fit::Misfit,
            "free" => Fit::Free,
            _ => Fit::Untyped,
        };
        fit_is(fit, word)
    }

    /// `has:`: the key is there as a `required` place reads it
    /// (`Calculus.Instance.has_iff_present`); a boolean is a value only
    /// for a key a field of the record's kind chain declares. While a
    /// kind of the chain does not read, a key none of the others declares
    /// may be its field, so what the answer turns on that is unknown
    /// (#1659).
    fn has(&self, rec: &Rec, raw: Option<&Value>, key: &str) -> Fact {
        let Some(raw) = raw else {
            return Fact::Unknown;
        };
        let (mut typed, mut whole) = (None, true);
        if let (Some(v), Some(kind)) = (self.vocab, rec.field("kind")) {
            match owner(&v.kinds, "", &kind) {
                Owner::Read(hit) => {
                    let keys = typed_keys(v, hit.index);
                    typed = keys.iter().find(|(k, _)| k == key).map(|(_, t)| *t);
                    let (chain, rooted) = v.chain(hit.index);
                    whole = rooted
                        && (chain.iter())
                            .all(|i| v.kinds.files.get(*i).is_some_and(|f| f.value.is_ok()));
                }
                Owner::Unread => whole = false,
                Owner::Absent => {}
            }
        }
        let there = |typed| live::present(Some(raw), key, typed);
        match typed {
            Some(typed) => known(there(typed)),
            None => {
                let untyped = there(live::Typed::No);
                let may = [live::Typed::Value, live::Typed::List];
                match whole || may.into_iter().all(|t| there(t) == untyped) {
                    true => known(untyped),
                    false => Fact::Unknown,
                }
            }
        }
    }

    /// `out:` and `in:`: the index's live edges, each `from` read as the
    /// count reads it ([`link_end`], #343), the witness with the file and
    /// line of the relationship record that made it
    /// (`Calculus.Instance.outAtom`, `inAtom`).
    fn link(&self, at: usize, rec: &Rec, (out, rel): (bool, &str)) -> Result<(Fact, Option<More>)> {
        let Some(Prep::Link(end, closes)) = self.prep.get(at) else {
            return Ok((Fact::Unknown, None));
        };
        match end {
            Target::Any if out => Ok(self.out(rec, rel, closes)),
            Target::Any => self.edges(rec, (out, rel), None, closes),
            Target::One(end) => self.edges(rec, (out, rel), Some(end), closes),
            // Another name of two records: "no" only when it is "no" of each,
            // a doubt otherwise, never a match (`Calculus.Instance.overTarget`).
            Target::Many(ids) => {
                for id in ids {
                    if self.edges(rec, (out, rel), Some(id), closes)?.0 != Fact::Unmet {
                        return Ok((Fact::Unknown, None));
                    }
                }
                Ok((Fact::Unmet, None))
            }
        }
    }

    /// `out:R`: the snapshot's answer, the one the count of `R` reads
    /// (`Calculus.Instance.out_is_count`); the witness is the first end's
    /// relationship record.
    fn out(&self, rec: &Rec, rel: &str, closes: &Closes) -> (Fact, Option<More>) {
        let facts = self.snap.facts(&rec.id, rel, None, closes);
        let via = (facts.ends.first())
            .and_then(|(to, at)| at.first().map(|(path, line)| (to, path, line)));
        let via = via.map(|(to, path, line)| More {
            label: "via",
            text: format!("{} {rel} {to}", rec.id),
            path: Some(path.clone()),
            line: Some(*line),
            ..More::default()
        });
        (facts.out, via.filter(|_| facts.out == Fact::Met))
    }

    /// `out:R=T`, `in:R` and `in:R=S` over the index's edges, a record
    /// whose word is not text left out of them (a remainder member, #383).
    fn edges(
        &self,
        rec: &Rec,
        (out, rel): (bool, &str),
        end: Option<&String>,
        closes: &Closes,
    ) -> Result<(Fact, Option<More>)> {
        let end = end.cloned();
        let mut doubt = false;
        let conn = &self.session.conn;
        for edge in link_end::edges(conn, &rec.id, (out, rel), end.as_deref())? {
            if self.snap.invalid(&edge.path) {
                continue;
            }
            let (other, path, line) = (edge.other, edge.path, edge.line);
            // `from`: whether the link is from the one asked about; one
            // that may be it (an ambiguous name) is a doubt while the link
            // is live or untold, never a match or a miss.
            match (edge.from, closes.live(&edge.status)) {
                (Fact::Unmet, _) | (_, Fact::Unmet) => {}
                (Fact::Unknown, _) | (Fact::Met, Fact::Unknown) => doubt = true,
                (Fact::Met, Fact::Met) => {
                    let (src, dst) = match out {
                        true => (rec.id.as_str(), other.as_str()),
                        false => (other.as_str(), rec.id.as_str()),
                    };
                    let via = More {
                        label: "via",
                        text: format!("{src} {rel} {dst}"),
                        path: Some(path),
                        line: Some(line),
                        ..More::default()
                    };
                    return Ok((Fact::Met, Some(via)));
                }
            }
        }
        // A live link written out whose end is no record here may be the
        // one asked for: not told.
        let key = (rec.id.clone(), rel.to_owned());
        let hidden = (out.then(|| self.unresolved.get(&key)).flatten())
            .is_some_and(|all| all.iter().any(|s| closes.live(s) != Fact::Unmet));
        let fact = match doubt || hidden {
            true => Fact::Unknown,
            false => search(self.whole, false),
        };
        Ok((fact, None))
    }
}

/// The records a target names, by ID; text no record answers to stays as
/// written (no edge has it, so it is "none" when the KB is whole); another
/// name of two records is each of them, never a choice (#380).
fn end_id(session: &Session<'_>, text: &str) -> Result<Target> {
    Ok(match query::resolve(&session.conn, text)? {
        query::Resolved::One(rec) => Target::One(rec.id),
        query::Resolved::Many(recs) => Target::Many(recs.into_iter().map(|r| r.id).collect()),
        query::Resolved::None => Target::One(text.to_owned()),
    })
}
