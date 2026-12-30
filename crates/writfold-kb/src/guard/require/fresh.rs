//! `plan.fresh` (#377): read through [`crate::runs::facts::read_plan_fresh`] (#1394).
use super::{Facts, Owed, Place};
use crate::runs::facts;
use crate::session::Session;
use writfold_core::guard::Fact;
use writfold_core::guard::require::Looked;
use writfold_core::planfresh::plan_fact;

pub(super) fn at(session: &Session<'_>, facts: &Facts, place: &Place) -> Owed {
    let cwd = match place {
        Place::At(cwd) => cwd,
        Place::Unknown(why) => return Owed::of(plan_fact(Looked::Failed, 0, 0), why.clone()),
    };
    let rec = match &facts.run {
        Ok(rec) => rec,
        Err(why) => return Owed::of(plan_fact(Looked::No, 0, 0), why.clone()),
    };
    let status = facts::read_plan_fresh(session, rec, cwd);
    let mut owed = Owed::of(status.fact, status.text);
    if status.fact == Fact::Met {
        owed.waived = status.waived;
    }
    owed
}

#[cfg(test)]
mod tests {
    use crate::plan::event::{Baseline, Done};
    use crate::plan::fold::Step;
    use crate::plan::premise::{JudgedPremise, Now, Recorded};
    use crate::runs::facts::Account;
    use writfold_core::guard::Fact;
    use writfold_core::pin::Pin;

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
            saw: Vec::new(),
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
            done: Some((String::new(), done.clone())),
            dones: vec![(String::new(), done)],
            skipped: None,
            skips: Vec::new(),
            untaken_skip: None,
            begin: Baseline::default(),
            saw: crate::plan::fold::StepSaw::default(),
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
        let owed = account.finish();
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
        let owed = account.finish();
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
            let owed = account.finish();
            assert_eq!(owed.fact, Fact::Unknown);
            let why = gates.err().unwrap_or("incomplete gate judgment");
            assert!(owed.text.contains(why), "{}", owed.text);
        }
        let mut member = step("b", &[("T", Now::Unreadable, Pin::Unreadable)]);
        member.premised.clear();
        let mut account = Account::default();
        account.record(&member, Ok(&[]));
        let owed = account.finish();
        assert_eq!(owed.fact, Fact::Unknown);
        assert!(
            owed.text
                .contains("cannot read premise T of step b (missing judgment)")
        );
    }
}
