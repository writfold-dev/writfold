//! Unit tests for `native::change` (#1736, #1740).
use super::*;

#[test]
fn observed_view_renews_named_never_whole_and_never_witnesses() {
    let v = observed(3);
    assert!(admits_named(v, 3));
    assert!(!admits_named(v, 4));
    assert!(!admits_whole(v, 3));
    assert!(!observed_saw(v, true, false));
    assert!(!observed_saw(v, true, true));
}

#[test]
fn renew_observed_never_mends_lost_or_stale() {
    assert_eq!(renew_observed(Held::None, 0, true, 1), Held::Named(1));
    assert_eq!(renew_observed(Held::Lost, 0, true, 1), Held::Lost);
    assert_eq!(renew_observed(Held::Whole(2), 2, true, 3), Held::Named(3));
    assert_eq!(renew_observed(Held::Whole(1), 2, true, 3), Held::Whole(1));
    assert_eq!(renew_observed(Held::Whole(2), 2, false, 3), Held::Whole(2));
}

#[test]
fn whole_needs_whole_view_and_unknown_never_admits() {
    let whole_ok = Entry {
        cell: 1,
        want: Want::Whole {
            allow_absent: false,
        },
        standing: Standing::Stands {
            held: Held::Whole(2),
            generation: 2,
        },
    };
    assert_eq!(admit(&[whole_ok]), Admitted::Yes);

    let named_only = Entry {
        standing: Standing::Stands {
            held: Held::Named(2),
            generation: 2,
        },
        ..whole_ok
    };
    assert_eq!(
        admit(&[named_only]),
        Admitted::Refused {
            at: 0,
            why: Refusal::NotWhole
        }
    );

    for want in [
        Want::Absent,
        Want::Whole { allow_absent: true },
        Want::Whole {
            allow_absent: false,
        },
        Want::Named,
        Want::Found,
    ] {
        assert_eq!(
            admit(&[Entry {
                cell: 1,
                want,
                standing: Standing::Unknown
            }]),
            Admitted::Refused {
                at: 0,
                why: Refusal::Unknown
            }
        );
    }
}

#[test]
fn move_cells_orders_target_first_and_rejects_same_cell() {
    let pair = move_cells(
        1,
        2,
        Standing::Stands {
            held: Held::None,
            generation: 0,
        },
        Standing::Absent,
    );
    assert_eq!(pair.first.cell, 2);
    assert_eq!(pair.first.want, Want::Absent);
    assert_eq!(pair.second.cell, 1);
    assert_eq!(pair.second.want, Want::Found);
    assert_eq!(admit(&[pair.first, pair.second]), Admitted::Yes);

    let self_move = move_cells(
        1,
        1,
        Standing::Stands {
            held: Held::None,
            generation: 0,
        },
        Standing::Absent,
    );
    assert_eq!(
        admit(&[self_move.first, self_move.second]),
        Admitted::Refused {
            at: 1,
            why: Refusal::Duplicate
        }
    );
}

#[test]
fn stands_classifies_all_some_and_none() {
    assert_eq!(stands(&[]), Stands::None);
    assert_eq!(stands(&[Found::Old, Found::Other]), Stands::None);
    assert_eq!(stands(&[Found::New, Found::New]), Stands::All);
    assert_eq!(
        stands(&[Found::New, Found::Old, Found::New]),
        Stands::Some { hold: 2 }
    );
}
