//! Unit tests for `native::verdict` (#1741).
use super::*;

#[test]
fn start_only_while_every_read_cell_is_unchanged() {
    assert!(cell_unchanged(7, 7));
    assert!(!cell_unchanged(7, 8));

    assert_eq!(recheck(false), VerdictAction::Start);
    assert_eq!(recheck(true), VerdictAction::Rejudge);

    let clean = [
        ReadStamp {
            at_judgement: 1,
            at_start: 1,
        },
        ReadStamp {
            at_judgement: 9,
            at_start: 9,
        },
    ];
    assert!(all_unchanged(&clean));
    assert_eq!(check_stamps(&clean), VerdictAction::Start);

    let moved = [
        ReadStamp {
            at_judgement: 1,
            at_start: 1,
        },
        ReadStamp {
            at_judgement: 9,
            at_start: 10,
        },
    ];
    assert!(!all_unchanged(&moved));
    assert_eq!(check_stamps(&moved), VerdictAction::Rejudge);
}

#[test]
fn approval_holds_unless_shown_moved_or_revoked() {
    assert!(approval_holds(false, false));
    assert!(!approval_holds(true, false));
    assert!(!approval_holds(false, true));
    assert!(!approval_holds(true, true));
}
