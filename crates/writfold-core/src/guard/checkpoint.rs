//! `checkpoint.fresh` (#474, `proofs/Calculus/Checkpoint.lean`): a
//! checkpoint covers every effect this session recorded since the last
//! context cut. The caller reads the ledger lines since that cut and
//! classifies each one (tested); this decides.
//!
//! Laws: `fresh_iff` (over a whole ledger, met exactly when no write,
//! shell or publish line follows the last checkpoint line, or there is no
//! such line at all) and `fresh_unknown_unless_whole` (a ledger that was
//! not read whole is unknown, so `unknown_never_passes` applies).
use super::Fact;
use super::require::Ledger;

/// One ledger line since the last cut, as far as freshness cares.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Line {
    /// A read, a lookup or anything else that changes nothing.
    Quiet,
    /// A file write or an edit.
    Write,
    /// A shell command.
    Shell,
    /// A commit, a push or a posted delivery.
    Publish,
    /// A recorded `kb checkpoint`.
    Checkpoint,
}

/// `checkpoint.fresh` over the ledger lines since the last cut, oldest
/// first.
pub fn checkpoint_fresh(ledger: Ledger, lines: &[Line]) -> Fact {
    match ledger {
        Ledger::Whole => {}
        Ledger::Partial | Ledger::Unreadable | Ledger::Unreported | Ledger::None => {
            return Fact::Unknown;
        }
    }
    let mut fresh = true;
    let mut index = 0;
    while index < lines.len() {
        match lines[index] {
            Line::Write | Line::Shell | Line::Publish => fresh = false,
            Line::Checkpoint => fresh = true,
            Line::Quiet => {}
        }
        index += 1;
    }
    if fresh { Fact::Met } else { Fact::Unmet }
}

#[cfg(test)]
mod tests {
    use super::{Line, checkpoint_fresh};
    use crate::guard::Fact;
    use crate::guard::require::Ledger;
    use alloc::vec::Vec;

    const LINES: [Line; 5] = [
        Line::Quiet,
        Line::Write,
        Line::Shell,
        Line::Publish,
        Line::Checkpoint,
    ];

    fn effect(l: Line) -> bool {
        matches!(l, Line::Write | Line::Shell | Line::Publish)
    }

    /// Met exactly when every effect has a checkpoint after it.
    fn expected(lines: &[Line]) -> Fact {
        let covered = lines
            .iter()
            .enumerate()
            .all(|(i, l)| !effect(*l) || lines.iter().skip(i + 1).any(|x| *x == Line::Checkpoint));
        if covered { Fact::Met } else { Fact::Unmet }
    }

    fn check(lines: &mut Vec<Line>, left: usize) {
        assert_eq!(
            checkpoint_fresh(Ledger::Whole, lines),
            expected(lines),
            "{lines:?}"
        );
        for other in [
            Ledger::Partial,
            Ledger::Unreadable,
            Ledger::Unreported,
            Ledger::None,
        ] {
            assert_eq!(checkpoint_fresh(other, lines), Fact::Unknown);
        }
        if left > 0 {
            for l in LINES {
                lines.push(l);
                check(lines, left - 1);
                lines.pop();
            }
        }
    }

    #[test]
    fn every_ledger_up_to_five_lines() {
        check(&mut Vec::new(), 5);
    }
}
