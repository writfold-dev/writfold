//! A replaced record's chain (#256): from a superseded (or rejected)
//! decision along `superseded_by` to the record that answers now.
//!
//! The walk reads the index; what the chain tells is the kernel's
//! ([`writfold_core::revision::hop`] for each link,
//! [`writfold_core::revision::successor`] over them): a current successor
//! only when every link names one ID that exactly one record answers, and
//! none when a link is missing, branches, comes back or the walk is cut.
//! Tested, not proved.
use crate::emit::More;
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use writfold_core::revision::{Hop, Successor, hop, successor};

/// The most links a walk follows.
pub const MOST: usize = 16;

/// What a walk found.
#[derive(Clone, Debug)]
pub struct Chain {
    /// The record the walk stopped at: the told successor, the record
    /// itself when it is not replaced, or the last record before a link
    /// that did not resolve.
    pub last: Rec,
    /// The records left behind, in order (the first is the one asked about).
    pub passed: Vec<String>,
    pub told: Successor,
    /// Why no successor is told, when none is.
    pub why: Option<String>,
}

fn replaced(rec: &Rec) -> bool {
    matches!(rec.status.as_deref(), Some("superseded" | "rejected"))
}

/// How many files claim `id`.
fn claimed(session: &Session<'_>, id: &str) -> Result<usize> {
    let n: i64 =
        session
            .conn
            .query_row("SELECT count(*) FROM claims WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// One link from `rec`: how it resolved, the next record when it did, and
/// why when it did not. `None` when `rec` ends the chain.
fn link(
    session: &Session<'_>,
    rec: &Rec,
    passed: &[String],
) -> Result<Option<(Hop, Option<Rec>, String)>> {
    if !replaced(rec) {
        return Ok(None);
    }
    let names = rec.list("superseded_by");
    let id = match names.as_slice() {
        [] if rec.status.as_deref() == Some("rejected") => return Ok(None),
        [] => {
            let why = format!("{} is superseded and names no successor", rec.id);
            return Ok(Some((Hop::Missing, None, why)));
        }
        [one] => match one.strip_prefix("proposal/") {
            Some(_) => one.clone(),
            None => format!("proposal/{one}"),
        },
        many => {
            let why = format!("{} names {} successors", rec.id, many.len());
            return Ok(Some((Hop::Branch, None, why)));
        }
    };
    if passed.len() > MOST {
        let why = format!("the chain is longer than {MOST} links");
        return Ok(Some((Hop::Cut, None, why)));
    }
    let found = (claimed(session, &id)?, query::record(&session.conn, &id)?);
    Ok(Some(match found {
        (0, _) | (_, None) => {
            let why = format!("{} names {id}, which no record answers", rec.id);
            (Hop::Missing, None, why)
        }
        (1, Some(_)) if passed.contains(&id) => {
            let head = passed.first().map_or("", String::as_str);
            let why = format!("{id} is already on the chain from {head}");
            (Hop::Revisit, None, why)
        }
        (1, next) => (Hop::One, next, String::new()),
        (n, _) => {
            let why = format!("{n} files claim {id}, which {} names", rec.id);
            (Hop::Branch, None, why)
        }
    }))
}

/// Walk `rec`'s replacement chain.
pub fn walk(session: &Session<'_>, rec: Rec) -> Result<Chain> {
    let mut members = Vec::new();
    let mut passed = vec![rec.id.clone()];
    let mut current = rec;
    let mut why = None;
    while let Some((link, next, said)) = link(session, &current, &passed)? {
        members.push(hop(link));
        match next {
            Some(next) => {
                passed.push(next.id.clone());
                current = next;
            }
            None => {
                why = Some(said);
                break;
            }
        }
    }
    passed.pop();
    let told = successor(&members);
    let why = why.filter(|_| told == Successor::Unknown);
    Ok(Chain {
        last: current,
        passed,
        told,
        why,
    })
}

/// The `via:` line of a replaced record's `status`: its told successor, or
/// why none can be told. Nothing when the record is not replaced.
pub fn line(chain: &Chain) -> Option<More> {
    match chain.told {
        Successor::Itself => None,
        Successor::Told => Some(More {
            label: "via",
            text: format!(
                "live successor {} [{}]",
                chain.last.id,
                chain.last.status.clone().unwrap_or_default()
            ),
            path: Some(chain.last.path.clone()),
            line: Some(chain.last.line),
            ..More::default()
        }),
        Successor::Unknown => Some(More {
            label: "via",
            text: format!(
                "successor unknown: {}",
                chain.why.clone().unwrap_or_default()
            ),
            flags: vec!["successor-unknown".into()],
            ..More::default()
        }),
    }
}
