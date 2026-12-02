//! Law L, passage (RFC 2026-11-29-run-records, #241): how a change to a
//! record's state is answered. A change is clean only when every
//! requirement its policy names is met now; with no policy it is clean, a
//! declared exemption. The way past (an unfinished run closed on the
//! record, and later a skip, a repin or a waiver) is asked for by name,
//! needs a reason and is never the clean passage. Translated and proved
//! (`proofs/Writfold/Passage.lean`), linked to `Calculus.pass`.

use crate::guard::{Fact, all_met};

/// How a change to a record's state is answered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Passage {
    /// Every requirement held, or none was asked.
    Clean,
    /// The declared way past, taken by name, with its reason.
    OnRecord,
    Refused,
}

/// `asked`: a policy names requirements; `facts`: what each one is now;
/// `past`: the request takes the way past; `reasoned`: it carries a reason.
pub fn pass(asked: bool, facts: &[Fact], past: bool, reasoned: bool) -> Passage {
    if past {
        if reasoned {
            Passage::OnRecord
        } else {
            Passage::Refused
        }
    } else if !asked || all_met(facts) {
        Passage::Clean
    } else {
        Passage::Refused
    }
}

/// [`pass`] over a policy that names `names` requirements, judged as
/// `facts` (`Calculus.owed`, #294). No names, no policy: the declared
/// exemption. Names with as many facts: the policy. Names with any other
/// number of facts, a list that lost some: one requirement that could not
/// be told, so the change is never clean (`pass(true, &[], ..)` is clean,
/// and a miscounted list must not reach it).
pub fn pass_named(names: usize, facts: &[Fact], past: bool, reasoned: bool) -> Passage {
    if names == 0 {
        pass(false, facts, past, reasoned)
    } else if facts.len() == names {
        pass(true, facts, past, reasoned)
    } else {
        pass(true, &[Fact::Unknown], past, reasoned)
    }
}

#[cfg(test)]
mod tests {
    use super::{Passage, pass, pass_named};
    use crate::guard::Fact;

    #[test]
    fn the_table() {
        let met = [Fact::Met, Fact::Met];
        let unmet = [Fact::Met, Fact::Unmet];
        let unknown = [Fact::Unknown];
        assert_eq!(pass(true, &unmet, true, true), Passage::OnRecord);
        assert_eq!(pass(false, &met, true, false), Passage::Refused);
        assert_eq!(pass(false, &unmet, false, false), Passage::Clean);
        assert_eq!(pass(true, &met, false, false), Passage::Clean);
        assert_eq!(pass(true, &[], false, false), Passage::Clean);
        assert_eq!(pass(true, &unmet, false, true), Passage::Refused);
        assert_eq!(pass(true, &unknown, false, true), Passage::Refused);
    }

    #[test]
    fn a_named_requirement_with_no_fact_is_never_clean() {
        let met = [Fact::Met, Fact::Met];
        assert_eq!(pass_named(0, &[], false, false), Passage::Clean);
        assert_eq!(pass_named(0, &[Fact::Unmet], false, false), Passage::Clean);
        assert_eq!(pass_named(2, &met, false, false), Passage::Clean);
        assert_eq!(
            pass_named(2, &[Fact::Met, Fact::Unmet], false, false),
            Passage::Refused
        );
        for facts in [&[][..], &met[..1], &[Fact::Met, Fact::Met, Fact::Met][..]] {
            assert_eq!(pass_named(2, facts, false, true), Passage::Refused);
            assert_eq!(pass_named(2, facts, true, true), Passage::OnRecord);
            assert_eq!(pass_named(2, facts, true, false), Passage::Refused);
        }
    }

    #[test]
    fn the_way_past_is_never_clean() {
        for asked in [false, true] {
            for reasoned in [false, true] {
                assert_ne!(pass(asked, &[Fact::Met], true, reasoned), Passage::Clean);
            }
        }
    }
}
