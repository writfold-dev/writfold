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

#[cfg(test)]
mod tests {
    use super::{Passage, pass};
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
    fn the_way_past_is_never_clean() {
        for asked in [false, true] {
            for reasoned in [false, true] {
                assert_ne!(pass(asked, &[Fact::Met], true, reasoned), Passage::Clean);
            }
        }
    }
}
