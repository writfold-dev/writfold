//! Every small budget checked against the laws in the module
//! documentation. The theorems in `proofs/Calculus/Budget.lean` hold for
//! every value; these keep the Rust tests honest on their own.
use super::*;

const VALUES: [u64; 4] = [0, 1, 5, u64::MAX];

#[test]
fn defaults_are_the_owners() {
    assert_eq!((DEFAULT_FUEL, DEFAULT_DEPTH, DEFAULT_LIVE), (20, 2, 8));
}

#[test]
fn a_child_gets_at_most_asked_and_at_most_left() {
    for fuel in VALUES {
        for asked in VALUES {
            let parent = root(fuel, 2);
            let (held, kid, verdict) = child(parent, asked, 8);
            assert_eq!(verdict, Verdict::Granted);
            assert!(kid.fuel <= asked && kid.fuel <= fuel);
            assert_eq!(kid.depth, 1);
            assert_eq!(held.fuel + held.reserved, fuel);
        }
    }
}

#[test]
fn spawns_stop_at_depth_zero_and_at_the_live_limit() {
    let (held, _, v) = child(root(10, 0), 5, 8);
    assert_eq!((v, held), (Verdict::NoDepth, root(10, 0)));
    let mut parent = root(100, 2);
    for _ in 0..3 {
        parent = child(parent, 1, 3).0;
    }
    let (same, _, v) = child(parent, 1, 3);
    assert_eq!((v, same), (Verdict::Full, parent));
}

#[test]
fn spend_refuses_at_zero_and_counts_down() {
    assert_eq!(spend(root(0, 1)), (root(0, 1), false));
    let (next, ok) = spend(root(3, 1));
    assert!(ok && next.fuel == 2);
}

#[test]
fn unspent_fuel_returns_exactly_once() {
    let (held, kid, _) = child(root(10, 2), 6, 8);
    let (spent, _) = spend(kid);
    let (back, closed, did) = refund(held, spent);
    assert!(did);
    assert_eq!((back.fuel, back.reserved, back.live), (9, 0, 0));
    assert_eq!(refund(back, closed), (back, closed, false));
}

#[test]
fn reservations_never_exceed_what_the_parent_held() {
    let mut parent = root(10, 3);
    let mut kids = alloc::vec![];
    for asked in [4, 4, 4] {
        let (held, kid, _) = child(parent, asked, 8);
        parent = held;
        kids.push(kid);
        assert_eq!(parent.fuel + parent.reserved, 10);
    }
    for kid in kids {
        parent = refund(parent, kid).0;
        assert!(parent.fuel + parent.reserved <= 10);
    }
    assert_eq!(parent, root(10, 3));
}
