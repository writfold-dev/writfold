//! Plan completeness over pinned splice covers (#1812): a pin names the
//! splice files written together; a plan missing any splice a pin covers is
//! a part of an unfinished write, never whole and never complete.

use crate::plan::first_owed;
use crate::policy::{Close, Facts, Summary, summary};

/// Whether a plan's recorded splices account for every splice its pins cover.
pub enum Whole {
    /// Every splice named by every pin is present.
    Whole,
    /// At least one splice named by a pin is missing: a plan part.
    Part,
}

/// Whether the plan is whole from the presence bit of every splice covered
/// by its pins (`Calculus.PlanPart.whole`).
pub fn whole(covered_present: &[bool]) -> Whole {
    match first_owed(covered_present) {
        None => Whole::Whole,
        Some(_) => Whole::Part,
    }
}

/// Whether `plan advance`, `plan skip` or another `plan use` may proceed on
/// a plan with completeness `w`: never on a part (`Calculus.PlanPart.admitsWork`).
pub fn admits_work(w: Whole) -> bool {
    matches!(w, Whole::Whole)
}

/// Plan summary over `closes` and `facts`, guarded by `w`
/// (`Calculus.PlanPart.summaryOver`): a plan read from a part is never
/// `Complete`, `CompleteWithExceptions` or `CompleteStale`, reading
/// `ClosedIncomplete` when closed and `Incomplete` when open.
pub fn summary_over(w: Whole, closes: &[Close], facts: &Facts) -> Summary {
    match w {
        Whole::Whole => summary(closes, facts),
        Whole::Part => {
            if facts.run_closed {
                Summary::ClosedIncomplete
            } else {
                Summary::Incomplete
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::Pin;

    #[test]
    fn missing_splice_makes_part_refuses_work_and_is_never_complete() {
        assert!(matches!(whole(&[]), Whole::Whole));
        assert!(matches!(whole(&[true, true, true]), Whole::Whole));
        assert!(matches!(whole(&[true, false, true]), Whole::Part));
        assert!(matches!(whole(&[false]), Whole::Part));
        assert!(admits_work(Whole::Whole));
        assert!(!admits_work(Whole::Part));
        let facts = Facts {
            run_closed: false,
            required_present: true,
            pin: Pin::Same,
            repinned: false,
            stale: false,
        };
        assert!(matches!(
            summary_over(Whole::Whole, &[Close::Passed], &facts),
            Summary::Complete
        ));
        assert!(matches!(
            summary_over(Whole::Part, &[Close::Passed], &facts),
            Summary::Incomplete
        ));
        let closed = Facts {
            run_closed: true,
            ..facts
        };
        assert!(matches!(
            summary_over(Whole::Part, &[Close::Passed], &closed),
            Summary::ClosedIncomplete
        ));
    }
}
