//! Which rules a hook decides through its view of the index (#1285).
use super::Place;
use crate::guard::rules::{Require, Rule};
use crate::guard::unbuilt;
use crate::index::lens::Unseen;
use crate::session::Session;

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

/// The session to decide from: the one through the hook's view when
/// there is one, else the index as `open` opens it. When that fails:
/// why the KB cannot be read, with why the hook had no view of its own
/// beside it when that adds something (#1441): not when the index failed
/// with the same error. And whether the reason is an index that is not
/// built or is behind ([`unbuilt::why`]).
pub(super) fn session<'a>(
    viewed: Result<Session<'a>, Unseen>,
    open: impl FnOnce() -> crate::error::Result<Session<'a>>,
) -> Result<Session<'a>, (String, bool)> {
    let unseen = match viewed {
        Ok(session) => return Ok(session),
        Err(why) => why.said(),
    };
    open().map_err(|error| {
        let (why, unbuilt) = match unbuilt::why(&error) {
            Some(why) => (why, true),
            None => (unbuilt::unread(&error), false),
        };
        // The same error on both ways is said once.
        match unseen.filter(|unseen| !why.contains(unseen.as_str())) {
            Some(unseen) => (
                format!("{why} (the hook did not read the changed files itself: {unseen})"),
                unbuilt,
            ),
            None => (why, unbuilt),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Place, Unseen, covered, listed, session};
    use crate::error::{KbError, KeptBehind};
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

    /// Why there was no view is said after the reason the index gave,
    /// and nothing is added when there is nothing to say.
    #[test]
    fn why_there_was_no_view_is_said_beside_the_reason() {
        let behind = || {
            Err(KbError::FarBehind {
                changed: 16,
                kept: KeptBehind::Many,
            })
        };
        let said = |unseen: Unseen| session(Err(unseen), behind).err();
        let plain = "cannot read the KB: its index is 16 files behind, with more references in \
                     the changed files than a hook derives. Run `writfold kb brief` by itself, \
                     then try again";
        assert_eq!(said(Unseen::Unasked), Some((plain.to_owned(), true)));
        let both = format!("{plain} (the hook did not read the changed files itself: index: x)");
        assert_eq!(said(Unseen::Failed("index: x".into())), Some((both, true)));
        let busy = session(Err(Unseen::Moving), || {
            Err(KbError::Busy(Duration::from_secs(1)))
        });
        let (why, unbuilt) = busy.err().unwrap_or_default();
        assert!(why.starts_with("cannot read the KB (its index is busy"));
        assert!(why.ends_with("changed during each of the hook's reads)"));
        assert!(!unbuilt);
        let same = session(Err(Unseen::Failed("index: no such thing".into())), || {
            Err(KbError::Mismatch("no such thing".into()))
        });
        let once = "cannot read the KB (index: no such thing)".to_owned();
        assert_eq!(same.err(), Some((once, false)));
    }
}
