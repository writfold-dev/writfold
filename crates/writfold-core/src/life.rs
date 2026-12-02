//! Law T (#269, #270): a state changes only along an edge of its table,
//! and only by a passage that edge takes. `change` is what an edge makes
//! of law L's answer (`passage::pass`). Translated and proved
//! (`proofs/Writfold/Life.lean`), linked to `Calculus.Way.take`.

use crate::passage::Passage;

/// Which passages an edge takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Writfold never writes this change.
    None,
    /// Only when every requirement holds.
    Clean,
    /// Only by the named way past, with its reason.
    Past,
    /// Either passage.
    Either,
}

/// Off the table, refused; an edge taken only cleanly refuses the way
/// past; an edge taken only by the way past refuses a clean answer;
/// otherwise law L's answer stands.
pub fn change(way: Way, answer: Passage) -> Passage {
    match way {
        Way::None => Passage::Refused,
        Way::Clean => match answer {
            Passage::OnRecord => Passage::Refused,
            Passage::Clean | Passage::Refused => answer,
        },
        Way::Past => match answer {
            Passage::Clean => Passage::Refused,
            Passage::OnRecord | Passage::Refused => answer,
        },
        Way::Either => answer,
    }
}

/// The way of one edge of a table that is data (law T, `Life.ofTable`,
/// #275): nothing leaves a final state, no state has an edge to itself,
/// and otherwise the edge is what the table lists.
pub fn way_of(final_from: bool, same: bool, listed: bool, past: bool) -> Way {
    if final_from || same {
        Way::None
    } else if listed {
        if past { Way::Either } else { Way::Clean }
    } else if past {
        Way::Past
    } else {
        Way::None
    }
}

/// Whether a table writes a change at all: the edges `kb vocab next`
/// lists are exactly those it does (`Calculus.Life.next`, #310).
pub fn takes(way: Way) -> bool {
    match way {
        Way::None => false,
        Way::Clean | Way::Past | Way::Either => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table() {
        let all = [Passage::Clean, Passage::OnRecord, Passage::Refused];
        for a in all {
            assert_eq!(change(Way::None, a), Passage::Refused);
            assert_eq!(change(Way::Either, a), a);
        }
        assert_eq!(change(Way::Clean, Passage::Clean), Passage::Clean);
        assert_eq!(change(Way::Clean, Passage::OnRecord), Passage::Refused);
        assert_eq!(change(Way::Past, Passage::Clean), Passage::Refused);
        assert_eq!(change(Way::Past, Passage::OnRecord), Passage::OnRecord);
        assert!(!takes(Way::None));
        for way in [Way::Clean, Way::Past, Way::Either] {
            assert!(takes(way));
        }
        assert_eq!(way_of(true, false, true, true), Way::None);
        assert_eq!(way_of(false, true, true, false), Way::None);
        assert_eq!(way_of(false, false, true, true), Way::Either);
        assert_eq!(way_of(false, false, true, false), Way::Clean);
        assert_eq!(way_of(false, false, false, true), Way::Past);
        assert_eq!(way_of(false, false, false, false), Way::None);
    }
}
