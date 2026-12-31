//! `close_requires` (#245): each requirement of a run policy judged for a
//! named run and its subject repository by the code a guard rule uses
//! ([`super::fact`]), so a close and a rule agree.
use super::{DEFAULT_SAW, Facts, Owed, fact, judge, step};
use crate::guard::rules::Require;
use crate::index::query::Rec;
use crate::runs::facts;
use crate::session::Session;
use crate::subject;
use std::path::Path;

/// Each requirement's fact for `rec`, with what is owed.
pub(crate) fn for_run(
    session: &Session<'_>,
    rec: &Rec,
    cwd: &Path,
    requires: &[Require],
) -> Vec<Owed> {
    let subject = match &session.git {
        None => Err("the KB is not under Git".to_owned()),
        Some(git) => {
            let recorded = facts::recorded_subject(session, rec);
            subject::locate(session.ws, git, None, cwd, recorded.as_deref())
                .map_err(|e| format!("cannot locate the repository ({e})"))
        }
    };
    let mut facts = Facts {
        run: Ok(rec.clone()),
        found: None,
        state: facts::run_state(session, rec),
        subject,
        gates: None,
        step: None,
        fresh: None,
        whole: None,
        closed: None,
        saw: None,
        actor_type: None,
        published: None,
        declared: None,
        prepared: None,
        delivery: None,
        settled_records: std::collections::BTreeMap::new(),
    };
    if requires
        .iter()
        .any(|r| matches!(r, Require::GatesMet | Require::Gate(_)))
    {
        facts.gates = Some(judge(session, &facts));
    }
    if requires
        .iter()
        .any(|r| matches!(r, Require::StepMet | Require::StepSettled))
    {
        facts.step = Some(step(session, &facts, cwd));
    }
    requires
        .iter()
        .map(|r| fact(&facts, DEFAULT_SAW, r))
        .collect()
}
