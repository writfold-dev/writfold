//! What each atom of a `--where` expression says of one asset record, as
//! the kernel's three-valued [`Fact`]: a value is compared by
//! `query::holds` (no coercion, an unread value is unknown), a negation
//! by `query::negate` (a doubt stays a doubt), a clause list by
//! `query::matched`. A subkind is `vocab::is_a`. `out:` and `in:` read a
//! link as the count does (`vocab::live`), `has:` a key as `required` does
//! (`vocab::present`) and `fit:` the fit `kb vocab check` prints, counted
//! relations included (`vocab::fit_is`; #340, `Calculus/Where.lean`). A
//! link absent from the index is "none" only when every file read, every
//! link's liveness was told and every live end resolved (`search`).
//! Tested IO: the SQL, and handing raw JSON to the kernel.
use super::expr::{Atom, Clause, Literal};
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::vocab::Vocabulary;
use crate::vocab::counted::{self, Ends};
use crate::vocab::live::{self, Closes};
use crate::vocab::names::Found;
use crate::vocab::places::{Owner, judge_with, owner};
use crate::vocab::places_kind::{seen, typed_keys};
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
    /// `out:` or `in:`: the record a target names, and what ends a link
    /// of the relation.
    Link(Option<String>, Closes),
}

/// An edge of one relation from or to a record: the other end, the status,
/// and the file and line of the record that made it.
type Edge = (String, String, String, u32);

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
    /// Every relationship record, when a `fit:` clause needs the counts.
    ends: Option<Ends>,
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
                    let end = end.as_deref().map(|e| end_id(session, e)).transpose()?;
                    Prep::Link(end, Closes::named(vocab, rel))
                }
                _ => Prep::Nothing,
            });
        }
        let unresolved = match clauses.iter().any(|c| matches!(c.atom, Atom::Out(..))) {
            true => unresolved(session)?,
            false => BTreeMap::new(),
        };
        let fits = clauses.iter().any(|c| matches!(c.atom, Atom::Fit(_)));
        let ends =
            (vocab.filter(|v| fits && counted::needed(v))).map(|_| Ends::load(&session.conn, None));
        Ok(Self {
            session,
            vocab,
            clauses,
            prep,
            whole,
            unresolved,
            ends,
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

    /// A matched record's row: judged with its counts when a `fit:` clause
    /// read them, so the row says the fit it matched on; else as cheap as
    /// any `find` row.
    pub fn row(&self, rec: &Rec) -> Row {
        match (self.vocab, &self.ends) {
            (Some(v), Some(ends)) => {
                let judged = judge_with(v, &self.session.conn, rec, Some(ends));
                crate::verbs::record_row_with(self.session, rec, Some(&judged))
            }
            _ => crate::verbs::record_row(self.session, rec),
        }
    }

    /// `fit:`: the record's fit as `kb vocab check` judges it, counted
    /// relations included (`Calculus.Instance.fit_atom_eq_fit`).
    fn fit(&self, rec: &Rec, word: &str) -> Fact {
        let Some(v) = self.vocab else {
            return Fact::Unknown;
        };
        let fit = judge_with(v, &self.session.conn, rec, self.ends.as_ref()).fit;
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
    /// for a key a field of the record's kind chain declares.
    fn has(&self, rec: &Rec, raw: Option<&Value>, key: &str) -> Fact {
        let Some(raw) = raw else {
            return Fact::Unknown;
        };
        let typed = match (self.vocab, rec.field("kind")) {
            (Some(v), Some(kind)) => match owner(&v.kinds, "", &kind) {
                Owner::Read(hit) => typed_keys(v, hit.index).iter().any(|k| k == key),
                _ => false,
            },
            _ => false,
        };
        known(live::present(Some(raw), key, typed))
    }

    /// `out:` and `in:`: the index's live edges, the witness with the file
    /// and line of the relationship record that made it
    /// (`Calculus.Instance.outAtom`, `inAtom`).
    fn link(&self, at: usize, rec: &Rec, (out, rel): (bool, &str)) -> Result<(Fact, Option<More>)> {
        let Some(Prep::Link(end, closes)) = self.prep.get(at) else {
            return Ok((Fact::Unknown, None));
        };
        let mut doubt = false;
        for (other, status, path, line) in self.edges(rec, (out, rel), end.as_deref())? {
            match closes.live(&status) {
                Fact::Met => {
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
                Fact::Unknown => doubt = true,
                Fact::Unmet => {}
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

    /// The edges of `rel` from (`out`) or to the record, narrowed to an
    /// end when the clause names one.
    fn edges(&self, rec: &Rec, (out, rel): (bool, &str), end: Option<&str>) -> Result<Vec<Edge>> {
        let (mine, theirs) = match out {
            true => ("src", "dst"),
            false => ("dst", "src"),
        };
        let sql = format!(
            "SELECT {theirs}, status, prov_path, prov_line FROM edges WHERE {mine} = ?1 \
             AND rel = ?2 AND (?3 IS NULL OR {theirs} = ?3) \
             ORDER BY src, rel, dst, prov_path, prov_line"
        );
        let mut statement = self.session.conn.prepare_cached(&sql)?;
        let rows = statement
            .query_map((&rec.id, rel, end), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

/// The record a target names, as its ID; text no record answers to stays
/// as written (no edge has it, so it is "none" when the KB is whole).
fn end_id(session: &Session<'_>, text: &str) -> Result<String> {
    Ok(match query::resolve(&session.conn, text)? {
        query::Resolved::One(rec) => rec.id,
        _ => text.to_owned(),
    })
}

fn unresolved(session: &Session<'_>) -> Result<BTreeMap<(String, String), Vec<String>>> {
    let mut statement = session.conn.prepare_cached(
        "SELECT r.src, r.rel, r.status FROM refs r WHERE r.origin = 'authored' AND NOT EXISTS \
         (SELECT 1 FROM edges e WHERE e.src = r.src AND e.rel = r.rel \
          AND e.prov_path = r.path AND e.prov_line = r.line)",
    )?;
    let rows = statement
        .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (key, status) in rows {
        out.entry(key).or_default().push(status);
    }
    Ok(out)
}
