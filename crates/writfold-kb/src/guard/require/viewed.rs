//! Which rules a hook decides through its view of the index (#1285).
use super::Place;
use crate::guard::rules::{Require, Rule};

/// Whether `require` is a fact that was tested through a hook's view of
/// the index ([`crate::index::lens`]): `run.current` reads the row of
/// `records` for the run the pointer names, and the others read nothing
/// from the index. The view covers no table that the facts left out
/// here read, so one of them would not be read through it.
fn covered(require: &Require) -> bool {
    match require {
        Require::RunCurrent
        | Require::CheckpointFresh
        | Require::SitesWhole
        | Require::Saw(..)
        | Require::Published
        | Require::Never
        | Require::Prepared(_) => true,
        Require::GatesMet
        | Require::Gate(_)
        | Require::ClosedWhenDone
        | Require::StepMet
        | Require::StepSettled
        | Require::PlanFresh
        | Require::DeliveryReady(_) => false,
    }
}

/// Whether this is a hook of the guard and every requirement of every
/// rule of `groups` is [`covered`]: what `index::lens::admit` is asked
/// with. One that is not makes the hook open the index for all of them
/// as it did before.
pub(super) fn listed(groups: &[(Place, Vec<&Rule>)]) -> bool {
    let mut rules = groups.iter().flat_map(|(_, rules)| rules.iter());
    crate::index::wait::work_left().is_some() && rules.all(|rule| rule.require.iter().all(covered))
}

#[cfg(test)]
mod tests {
    use super::{Place, covered, listed};
    use crate::guard::event::Kind;
    use crate::guard::rules::{self, Require, Rule};
    use crate::index::wait::Whole;
    use std::time::Duration;

    fn rule(require: &str) -> Result<Rule, String> {
        let text = format!(
            "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"pre-tool-use\"\ntools = [\"Bash\"]\nrequire = [{require}]\naction = \"deny\"\n"
        );
        rules::parse(&text, "r", ".writfold/guards/r.toml")
            .map_err(|e| format!("does not parse: {e:?}"))
    }

    /// The facts that read one row of `records` or nothing from the
    /// index, and no fact that reads another table.
    #[test]
    fn only_the_facts_that_were_tested_go_through_the_view() {
        let through = [
            Require::RunCurrent,
            Require::CheckpointFresh,
            Require::SitesWhole,
            Require::Saw(Kind::Shell, "make".into(), false),
            Require::Published,
            Require::Never,
            Require::Prepared("reviewer".into()),
        ];
        let as_before = [
            Require::GatesMet,
            Require::Gate("tests".into()),
            Require::ClosedWhenDone,
            Require::StepMet,
            Require::StepSettled,
            Require::PlanFresh,
            Require::DeliveryReady(None),
        ];
        assert!(through.iter().all(covered));
        assert!(!as_before.iter().any(covered));
    }

    /// One requirement outside the view, in any rule of any group, and
    /// the hook opens the index as before; and a command never uses the
    /// view.
    #[test]
    fn one_fact_outside_the_view_or_no_hook_and_the_index_is_opened_as_before() -> Result<(), String>
    {
        let current = rule("\"run.current\", \"never\"")?;
        let gates = rule("\"run.current\", \"gates.met\"")?;
        let at = || Place::Unknown("nowhere".into());
        let inside = [(at(), vec![&current]), (at(), vec![&current])];
        let outside = [(at(), vec![&current]), (at(), vec![&current, &gates])];
        assert!(!listed(&inside), "a command");
        let hook = Whole::begin(Some(Duration::from_secs(60)));
        assert!(listed(&inside));
        assert!(!listed(&outside));
        drop(hook);
        assert!(!listed(&inside), "the hook is over");
        Ok(())
    }
}
