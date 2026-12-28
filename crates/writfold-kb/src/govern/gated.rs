//! The gates a lifecycle edge needs (`[needs]`, #285): each named gate,
//! judged for the record being changed. A requirement is met only by a
//! passing receipt of the run whose subject is that record in these bytes
//! ([`crate::gate::record`]), taken under the gate's present definition
//! and over its present scope. The answer is
//! [`writfold_core::passage::pass_named`] over one fact per requirement, so
//! a requirement that is dropped or cannot be told is never a clean pass.
//! Reading the run, the record and the receipts is plumbing; the decision
//! is the kernel's.
use crate::error::KbError;
use crate::gate::record::{self, About};
use crate::gate::status::Filings;
use crate::index::query::Rec;
use crate::runs;
use crate::session::Session;
use crate::vocab::{Lifecycle, Need};
use crate::write::status::SetStatus;
use std::path::Path;
use writfold_core::gate::State;
use writfold_core::guard::Fact;

/// What the requirements of one edge stand at.
pub struct Owed {
    /// One fact per requirement, in the table's order.
    pub facts: Vec<Fact>,
    /// What is owed for each requirement that is not met.
    pub unmet: Vec<String>,
    /// The receipts that met the requirements that were.
    pub receipts: Vec<String>,
}

impl Owed {
    /// Every requirement stands at `fact` for the one reason `why`.
    fn all(need: &Need, fact: Fact, why: &str) -> Self {
        Owed {
            facts: vec![fact; need.gates.len()],
            unmet: need.gates.iter().map(|g| format!("{g}: {why}")).collect(),
            receipts: Vec::new(),
        }
    }
}

/// The need of the edge `from -> to`, matched by its parsed pair, so
/// `"a->b"` matches `"a -> b"` (owner, #320).
pub fn of<'a>(l: &'a Lifecycle, from: &str, to: &str) -> Option<&'a Need> {
    l.needs.iter().find(|n| n.edge.0 == from && n.edge.1 == to)
}

/// A note when the table spells the edge other than `a -> b`.
pub fn spelling(need: &Need) -> Option<String> {
    let canonical = format!("{} -> {}", need.edge.0, need.edge.1);
    (need.key.value != canonical).then(|| {
        format!(
            "[needs] key {:?} is matched by its edge, {canonical}; spell it that way",
            need.key.value
        )
    })
}

/// The command that would meet gate `id` for `record`.
fn next(id: &str, record: &str, s: &SetStatus) -> String {
    let run = s
        .run
        .as_ref()
        .map_or(String::new(), |r| format!(" --run {r}"));
    format!("writfold kb gate run {id} --record {record}{run}")
}

/// Judge each requirement of `need` for `rec`. A write passes the bytes
/// it was computed from in `bytes`, so the receipts are judged against
/// exactly what the write replaces (#324); a read passes `None` and the
/// record is read here.
pub fn judge(
    session: &Session<'_>,
    (rec, bytes): (&Rec, Option<&[u8]>),
    s: &SetStatus,
    cwd: &Path,
    need: &Need,
) -> Owed {
    let about = match bytes {
        Some(bytes) => record::of_bytes(rec, bytes),
        None => match record::about(session, rec) {
            Ok(about) => about,
            Err(e) => return Owed::all(need, Fact::Unknown, &e.to_string()),
        },
    };
    let run = match crate::gate::target(session, s.run.as_deref()) {
        Ok(run) => run,
        Err(e) => return Owed::all(need, Fact::Unknown, &format!("no run to judge in: {e}")),
    };
    let subject = match crate::gate::locate(session, &run, s.repo.as_deref(), cwd) {
        Ok(Some(subject)) => subject,
        Ok(None) => {
            let why = "no subject repository: run inside one, or pass --repo DIR";
            return Owed::all(need, Fact::Unknown, why);
        }
        Err(e) => return Owed::all(need, Fact::Unknown, &e.to_string()),
    };
    let filings = Filings::read(&session.ws.root, &runs::dir(&run), &run.id);
    let mut out = Owed {
        facts: Vec::new(),
        unmet: Vec::new(),
        receipts: Vec::new(),
    };
    for requirement in &need.gates {
        let one = one(session, &subject, &filings, requirement, &about, s);
        out.facts.push(one.0);
        out.unmet.extend(one.1);
        out.receipts.extend(one.2);
    }
    out
}

/// One requirement's fact, why it is not met, and the receipt that met it.
fn one(
    session: &Session<'_>,
    subject: &crate::gate::subject::Subject,
    filings: &Filings,
    requirement: &str,
    about: &About,
    s: &SetStatus,
) -> (Fact, Option<String>, Option<String>) {
    let Some(id) = requirement.strip_prefix("gate:").filter(|i| !i.is_empty()) else {
        let why = format!("{requirement}: only gate:<id> is read here");
        return (Fact::Unknown, Some(why), None);
    };
    match record::judge(session, subject, filings, id, about) {
        Ok(standing) if standing.state == State::Satisfied => (Fact::Met, None, standing.receipt),
        Ok(standing) => {
            let why = match standing.state {
                State::Open => "no receipt of this run is about it".to_owned(),
                State::Stale => {
                    "its receipt is about other bytes of the record, another definition or other content in scope".to_owned()
                }
                State::Failed => "its newest receipt failed".to_owned(),
                _ => "its newest receipt is unknown".to_owned(),
            };
            let fact = match standing.state {
                State::Unknown => Fact::Unknown,
                _ => Fact::Unmet,
            };
            let text = format!(
                "gate {id} passed for it: {why}; next: {}",
                next(id, &about.id, s)
            );
            (fact, Some(text), None)
        }
        Err(why) => (Fact::Unknown, Some(format!("gate {id}: {why}")), None),
    }
}

/// The refusal of an edge whose needs are not met.
pub fn refusal(edge: (&str, &str), id: &str, owed: &Owed, noted: bool) -> KbError {
    let (from, to) = edge;
    let mut text = format!("{from} -> {to} of {id} needs {}", owed.unmet.join("; and "));
    if noted {
        text.push_str(" (a note is not a way past a clean change)");
    }
    KbError::Refused(text)
}
