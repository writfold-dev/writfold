//! `plan.fresh` (#377): project the live done steps of the same fold and
//! judgments as `plan status` to the counts for `planfresh::plan_fact`.
use super::{Facts, Owed, Place, Waived};
use crate::plan::fold::Step;
use crate::plan::judge::Gate;
use crate::plan::premise::{self, JudgedPremise, Now};
use crate::plan::{Loaded, show};
use crate::session::Session;
use writfold_core::guard::Fact;
use writfold_core::guard::require::Looked;
use writfold_core::pin::Pin;
use writfold_core::plan::{Node, met_all, premise::stale};
use writfold_core::planfresh::plan_fact;

pub(super) fn at(session: &Session<'_>, facts: &Facts, place: &Place) -> Owed {
    let failed = |why| Owed::of(plan_fact(Looked::Failed, 0, 0), why);
    let cwd = match place {
        Place::At(cwd) => cwd,
        Place::Unknown(why) => return failed(why.clone()),
    };
    let rec = match &facts.run {
        Ok(rec) => rec,
        Err(why) => return Owed::of(plan_fact(Looked::No, 0, 0), why.clone()),
    };
    let loaded = match Loaded::open(session, Some(&rec.id), None, cwd) {
        Ok(loaded) => loaded,
        Err(e) => return failed(format!("cannot read the plan ({e})")),
    };
    let graph = &loaded.graph;
    if let Some((path, why)) = graph.invalid.first() {
        return failed(format!("cannot read the plan ({path}: {why})"));
    }
    let members: Vec<_> = graph
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.done.is_some() && !graph.superseded(&s.path))
        .collect();
    let mut account = Account::default();
    if members.is_empty() {
        return account.owed();
    }
    let judgments = match loaded.judged(session) {
        Ok(Some(rows)) => Ok(rows),
        Ok(None) => Err("no subject repository here".to_owned()),
        Err(e) => Err(format!("cannot judge the plan's gates ({e})")),
    };
    for (i, step) in members {
        let gates = judgments
            .as_deref()
            .map_err(String::as_str)
            .and_then(|rows| {
                rows.get(i)
                    .map(Vec::as_slice)
                    .ok_or("missing gate judgment")
            });
        account.record(step, gates);
    }
    account.owed()
}

#[derive(Default)]
struct Account {
    stale: Vec<String>,
    /// Includes doubts on stale steps for disclosure. Only the other
    /// steps go into the kernel's unread count.
    doubts: Vec<String>,
    unread: usize,
    waived: Vec<Waived>,
}

impl Account {
    fn record(&mut self, step: &Step, judgment: Result<&[Gate], &str>) {
        let mut doubts = Vec::new();
        let gates = match judgment {
            Ok(gates) => {
                if !gates.iter().map(|g| &g.id).eq(&step.gates) {
                    doubts.push(format!("incomplete gate judgment for step {}", step.path));
                }
                gates
            }
            Err(why) => {
                doubts.push(format!("cannot judge step {}: {why}", step.path));
                &[]
            }
        };
        let facts: Vec<_> = gates.iter().map(Gate::fact).collect();
        // A missing or ambiguous ID is a witness. Pin alone cannot
        // distinguish those cases from a file we could not read.
        let told = told_premises(step, &mut doubts);
        let pins: Vec<_> = told.iter().map(|j| j.pin).collect();
        let node = Node {
            done: true,
            skipped: step.skipped.is_some(),
        };
        if stale(&node, &met_all(&facts), false, &pins) {
            self.stale.push(witness(step, gates, &told));
        } else if !doubts.is_empty() {
            self.unread += 1;
        }
        if !doubts.is_empty() {
            self.doubts.push(doubts.join("; "));
        }
        for waiver in gates.iter().flat_map(|gate| &gate.waived) {
            if !self.waived.contains(waiver) {
                self.waived.push(waiver.clone());
            }
        }
    }

    fn owed(self) -> Owed {
        let fact = plan_fact(Looked::Read, self.stale.len(), self.unread);
        let mut text = Vec::new();
        for (word, steps) in [("stale", self.stale), ("unread", self.doubts)] {
            if let Some((first, rest)) = steps.split_first() {
                let more = match rest.len() {
                    0 => String::new(),
                    1 => format!(" (and 1 more {word} step; writfold kb plan status)"),
                    n => format!(" (and {n} more {word} steps; writfold kb plan status)"),
                };
                text.push(format!("{first}{more}"));
            }
        }
        let mut owed = Owed::of(fact, text.join("; "));
        if fact == Fact::Met {
            owed.waived = self.waived;
        }
        owed
    }
}

fn told_premises<'a>(step: &'a Step, doubts: &mut Vec<String>) -> Vec<&'a JudgedPremise> {
    let mut told = Vec::new();
    for recorded in step.done.iter().flat_map(|(_, d)| &d.premises) {
        match step.premised.iter().find(|j| &j.recorded == recorded) {
            Some(j) if !matches!(j.now, Now::Unreadable) => told.push(j),
            other => {
                let why = if other.is_none() {
                    "missing judgment"
                } else {
                    "unreadable"
                };
                doubts.push(format!(
                    "cannot read premise {} of step {} ({why})",
                    recorded.record, step.path
                ));
            }
        }
    }
    told
}

fn witness(step: &Step, gates: &[Gate], told: &[&JudgedPremise]) -> String {
    let owed: Vec<_> = gates.iter().filter(|g| !g.met()).collect();
    let mut parts = Vec::new();
    if !owed.is_empty() {
        parts.push(show::listed(&owed));
    }
    parts.extend(
        told.iter()
            .filter(|j| j.pin != Pin::Held)
            .map(|j| format!("premise {} [{}]", j.recorded.record, premise::word(j))),
    );
    // A refusal offers an agent's remedy, never a person's statement.
    let next = owed
        .first()
        .map(|g| show::next_or_why(g))
        .filter(|next| !next.contains("--by WHO"))
        .unwrap_or_else(|| "next: writfold kb plan status".into());
    format!(
        "step {} is done but no longer holds: {}; {next}",
        step.path,
        parts.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::{Account, Fact, JudgedPremise, Now, Pin, Step};
    use crate::plan::event::{Baseline, Done};
    use crate::plan::premise::Recorded;

    fn step(path: &str, pins: &[(&str, Now, Pin)]) -> Step {
        let premised: Vec<_> = pins
            .iter()
            .map(|(id, now, pin)| JudgedPremise {
                recorded: Recorded {
                    record: (*id).into(),
                    path: format!("{id}.md"),
                    blob: "a".into(),
                },
                now: now.clone(),
                pin: *pin,
                adoption: None,
            })
            .collect();
        let done = Done {
            node: path.into(),
            met: Vec::new(),
            premises: premised.iter().map(|j| j.recorded.clone()).collect(),
            records: Baseline::default(),
            recorded: String::new(),
        };
        Step {
            path: path.into(),
            id: path.into(),
            gates: Vec::new(),
            template: String::new(),
            digest: String::new(),
            source: String::new(),
            splice: String::new(),
            usage: 0,
            root: true,
            locked: false,
            done: Some((String::new(), done)),
            skipped: None,
            untaken_skip: None,
            begin: Baseline::default(),
            repeat: None,
            premises: Vec::new(),
            premised,
        }
    }

    #[test]
    fn unread_only_is_unknown_and_names_the_first_doubt() {
        let mut account = Account::default();
        for name in ["a", "b", "c"] {
            account.record(
                &step(name, &[("T", Now::Unreadable, Pin::Unreadable)]),
                Ok(&[]),
            );
        }
        let owed = account.owed();
        assert_eq!(owed.fact, Fact::Unknown);
        assert!(
            owed.text
                .contains("cannot read premise T of step a (unreadable)")
        );
        assert!(owed.text.contains("and 2 more unread steps"));
    }

    #[test]
    fn a_mixed_step_counts_only_as_stale_but_reports_both_causes() {
        let mut account = Account::default();
        let mixed = step(
            "a",
            &[
                ("U", Now::Unreadable, Pin::Unreadable),
                ("M", Now::Missing, Pin::Unreadable),
            ],
        );
        account.record(&mixed, Ok(&[]));
        assert_eq!(account.unread, 0);
        account.record(
            &step("b", &[("A", Now::Ambiguous(2), Pin::Unreadable)]),
            Ok(&[]),
        );
        account.record(&step("c", &[]), Err("missing gate judgment"));
        assert_eq!(account.unread, 1);
        let owed = account.owed();
        assert_eq!(owed.fact, Fact::Unmet);
        assert!(
            owed.text
                .starts_with("step a is done but no longer holds: premise M [unresolved: missing]")
        );
        assert!(owed.text.contains("and 1 more stale step"));
        assert!(
            owed.text
                .contains("cannot read premise U of step a (unreadable)")
        );
        assert!(owed.text.contains("and 1 more unread step"));
    }

    #[test]
    fn absent_and_partial_judgments_never_read_as_empty() {
        let mut member = step("a", &[]);
        member.gates.push("unit".into());
        for gates in [Ok(&[][..]), Err("no subject repository here")] {
            let mut account = Account::default();
            account.record(&member, gates);
            let owed = account.owed();
            assert_eq!(owed.fact, Fact::Unknown);
            let why = gates.err().unwrap_or("incomplete gate judgment");
            assert!(owed.text.contains(why), "{}", owed.text);
        }
        let mut member = step("b", &[("T", Now::Unreadable, Pin::Unreadable)]);
        member.premised.clear();
        let mut account = Account::default();
        account.record(&member, Ok(&[]));
        let owed = account.owed();
        assert_eq!(owed.fact, Fact::Unknown);
        assert!(
            owed.text
                .contains("cannot read premise T of step b (missing judgment)")
        );
    }
}
