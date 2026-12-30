//! Check the identities in a done event against its step's snapshot, not
//! today's definitions, verdicts or premise revisions.
use crate::deliver::step::{bound_id, mode_of};
use std::collections::BTreeSet;
use writfold_core::gate::premise::same_set;
use writfold_core::reroute;

fn matches<'a>(declared: &[String], recorded: impl Iterator<Item = &'a String>) -> bool {
    let bytes = |id: &String| id.as_bytes().to_vec();
    let expected: Vec<_> = declared.iter().map(bytes).collect();
    let found: Vec<_> = recorded.map(bytes).collect();
    same_set(&expected, &found)
}

/// Both event versions record IDs in declaration order. `deliver:` and
/// `posted:` are separate step words; an implicit `agent:` pin is not one.
pub(in crate::plan) fn validate(graph: &super::Graph) -> Result<(), String> {
    let mut spent = BTreeSet::new();
    let mut previous = 0;
    let mut prev_multi = false;
    for step in &graph.steps {
        let begin = step.begin.entries;
        let end = step.end().map_or(begin, |b| b.entries);
        let fresh = step.dones.iter().all(|(path, done)| {
            let dir = path.rsplit_once("/plan/").map(|(dir, _)| dir);
            done.met
                .iter()
                .filter(|m| mode_of(&m.gate).is_some())
                .all(|m| {
                    dir.zip(m.evidence.as_deref())
                        .and_then(|(run, file)| bound_id(run, file))
                        .is_some_and(|id| spent.insert(id))
                })
        });
        let multi = step.dones.len() > 1 || (!step.dones.is_empty() && !step.skips.is_empty());
        let segment_ok = if multi || prev_multi {
            fresh
        } else {
            reroute::segment(previous, begin, end, fresh)
        };
        if !segment_ok {
            return Err(format!(
                "{}: checkpoint order or delivery binding conflict",
                step.path
            ));
        }
        previous = end;
        prev_multi = multi;
        for (path, done) in &step.dones {
            if !matches(&step.gates, done.met.iter().map(|m| &m.gate)) {
                return Err(format!("{path}: met gates do not match {}", step.path));
            }
            if !matches(&step.premises, done.premises.iter().map(|p| &p.record)) {
                return Err(format!(
                    "{path}: recorded premises do not match {}",
                    step.path
                ));
            }
        }
    }
    Ok(())
}
