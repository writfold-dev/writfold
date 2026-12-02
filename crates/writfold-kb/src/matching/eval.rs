//! What each atom of a `--where` expression says of one asset record, as
//! the kernel's three-valued [`Fact`]: a value is compared by
//! `query::holds` (no coercion, an unread value is unknown), a negation
//! by `query::negate` (a doubt stays a doubt), a clause list by
//! `query::matched`. A subkind is `vocab::is_a`. A link absent from the
//! index is "none" only when every file read and every end resolved
//! (`search`). Tested IO: the SQL, and handing raw JSON to the kernel.
use super::expr::{Atom, Clause, Literal};
use crate::emit::More;
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::vocab::Vocabulary;
use crate::vocab::names::Found;
use crate::vocab::places::{Owner, judge, owner};
use crate::vocab::places_kind::seen;
use rusqlite::OptionalExtension;
use serde_json::Value;
use std::collections::BTreeSet;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::query::{Lit, holds, matched, negate};
use writfold_core::vocab::{Fit, Seen, is_a};

/// What a clause needs resolved once, before any record is judged.
enum Prep {
    Nothing,
    /// `is:`: the kinds that are the named one.
    Kinds(Vec<bool>),
    /// `out:` or `in:` with a target: the record it names.
    End(String),
}

pub struct Evaluator<'s, 'a> {
    session: &'s Session<'a>,
    vocab: Option<&'s Vocabulary>,
    clauses: &'s [Clause],
    prep: Vec<Prep>,
    /// Every file read and the index is current: "none" may be said.
    whole: bool,
    /// `(source, relation)` of a reference no edge resolved: a link out
    /// that exists and whose end is not a record here.
    unresolved: BTreeSet<(String, String)>,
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
                (Atom::Out(_, Some(end)) | Atom::In(_, Some(end)), _) => {
                    Prep::End(end_id(session, end)?)
                }
                _ => Prep::Nothing,
            });
        }
        let unresolved = match clauses.iter().any(|c| matches!(c.atom, Atom::Out(..))) {
            true => unresolved(session)?,
            false => BTreeSet::new(),
        };
        Ok(Self {
            session,
            vocab,
            clauses,
            prep,
            whole,
            unresolved,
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
            Atom::Has(key) => plain(has(raw, key)),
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

    fn fit(&self, rec: &Rec, word: &str) -> Fact {
        let Some(v) = self.vocab else {
            return Fact::Unknown;
        };
        let fit = judge(v, &self.session.conn, rec).fit;
        let (name, told) = match fit {
            Fit::Fits => ("fits", true),
            Fit::Misfit => ("misfit", true),
            Fit::Free => ("free", true),
            Fit::Untyped => ("untyped", false),
        };
        match (told, name == word) {
            (_, true) => Fact::Met,
            (true, false) => Fact::Unmet,
            // Untyped: it could not be told, so no other word is refused.
            (false, false) => Fact::Unknown,
        }
    }

    /// `out:` and `in:`: the index's edges, each with the file and line
    /// of the relationship record that made it.
    fn link(&self, at: usize, rec: &Rec, (out, rel): (bool, &str)) -> Result<(Fact, Option<More>)> {
        let end = match self.prep.get(at) {
            Some(Prep::End(id)) => Some(id.as_str()),
            _ => None,
        };
        let (mine, theirs) = match out {
            true => ("src", "dst"),
            false => ("dst", "src"),
        };
        let sql = format!(
            "SELECT src, dst, prov_path, prov_line FROM edges WHERE {mine} = ?1 AND rel = ?2 \
             AND (?3 IS NULL OR {theirs} = ?3) ORDER BY src, rel, dst, prov_path, prov_line LIMIT 1"
        );
        let found = (self.session.conn.prepare_cached(&sql)?)
            .query_row((&rec.id, rel, end), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get(2)?,
                    r.get(3)?,
                ))
            })
            .optional()?;
        if let Some((src, dst, path, line)) = found {
            let via = More {
                label: "via",
                text: format!("{src} {rel} {dst}"),
                path: Some(path),
                line: Some(line),
                ..More::default()
            };
            return Ok((Fact::Met, Some(via)));
        }
        // A link written out whose end is no record here may be the one
        // asked for: not told.
        let hidden = out && self.unresolved.contains(&(rec.id.clone(), rel.to_owned()));
        let fact = match hidden {
            true => Fact::Unknown,
            false => search(self.whole, false),
        };
        Ok((fact, None))
    }
}

/// Whether a key holds a value (`false` and `0` are values).
fn has(raw: Option<&Value>, key: &str) -> Fact {
    let Some(raw) = raw else {
        return Fact::Unknown;
    };
    known(match raw.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(_) => true,
    })
}

/// The record a target names, as its ID; text no record answers to stays
/// as written (no edge has it, so it is "none" when the KB is whole).
fn end_id(session: &Session<'_>, text: &str) -> Result<String> {
    Ok(match query::resolve(&session.conn, text)? {
        query::Resolved::One(rec) => rec.id,
        _ => text.to_owned(),
    })
}

fn unresolved(session: &Session<'_>) -> Result<BTreeSet<(String, String)>> {
    let mut statement = session.conn.prepare_cached(
        "SELECT DISTINCT r.src, r.rel FROM refs r WHERE r.origin = 'authored' AND NOT EXISTS \
         (SELECT 1 FROM edges e WHERE e.src = r.src AND e.rel = r.rel \
          AND e.prov_path = r.path AND e.prov_line = r.line)",
    )?;
    let rows = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    Ok(rows)
}
