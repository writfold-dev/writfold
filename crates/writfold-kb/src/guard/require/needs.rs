//! `needs` at `agent prepare` (#154): each gate a skill or profile needs,
//! judged for the run and its subject repository by the code a guard rule's
//! `gate:<id>` requirement uses ([`super::fact`]), so the two agree. The
//! decision is [`writfold_core::invoke::prepare`] over these facts.
use super::{DEFAULT_SAW, Facts, fact, judge};
use crate::gate::subject::Subject;
use crate::guard::rules::Require;
use crate::index::query::Rec;
use crate::runs;
use crate::session::Session;
use writfold_core::guard::Fact;

/// Each needed gate's fact, with what is owed when it is not met and the
/// receipt or statement it stood on (#167).
pub(crate) fn judge_needs(
    session: &Session<'_>,
    rec: &Rec,
    subject: Option<Subject>,
    ids: &[String],
) -> Vec<(Fact, String, Option<String>)> {
    if ids.is_empty() {
        return Vec::new();
    }
    let mut facts = Facts {
        run: Ok(rec.clone()),
        found: None,
        state: runs::state(session, rec),
        subject: Ok(subject),
        gates: None,
        step: None,
        fresh: None,
        whole: None,
        closed: None,
        saw: None,
        actor_type: None,
        running: Vec::new(),
        published: None,
        declared: None,
        prepared: None,
        delivery: None,
    };
    facts.gates = Some(judge(session, &facts));
    ids.iter()
        .map(|id| {
            let owed = fact(&facts, DEFAULT_SAW, &Require::Gate(id.clone()));
            let basis = match &facts.gates {
                Some(Ok((lines, ..))) => (lines.iter())
                    .find(|g| &g.id == id)
                    .and_then(|g| g.basis.clone()),
                _ => None,
            };
            (owed.fact, owed.text, basis)
        })
        .collect()
}
