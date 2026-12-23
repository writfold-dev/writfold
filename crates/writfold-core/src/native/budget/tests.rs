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
fn a_child_gets_at_most_asked_its_cap_and_all_but_one() {
    for fuel in VALUES {
        for asked in VALUES {
            for cap in VALUES {
                let parent = root(fuel, 2);
                let (held, kid, verdict) = child(parent, asked, cap, 8);
                if fuel < 2 || asked == 0 || cap == 0 {
                    assert_eq!((verdict, held), (Verdict::NoRequests, parent));
                    continue;
                }
                assert_eq!(verdict, Verdict::Granted);
                assert!(kid.fuel >= 1 && held.fuel >= 1);
                assert!(kid.fuel <= asked && kid.fuel <= cap && kid.fuel < fuel);
                assert_eq!(kid.depth, 1);
                assert_eq!(held.fuel + held.reserved, fuel);
            }
        }
    }
}

#[test]
fn a_response_shares_what_the_parent_has() {
    // A coordinator of 20: one reader 9, two 6 each. The root's 100: eight
    // get 11 each.
    assert_eq!(share(20, 1, false), 9);
    assert_eq!(share(20, 2, false), 6);
    assert_eq!(share(100, 8, false), 11);
    // A named number may take the parent's part too.
    assert_eq!(share(20, 1, true), 19);
    assert_eq!(share(20, 2, true), 9);
    for fuel in VALUES {
        for together in VALUES {
            for named in [false, true] {
                let one = share(fuel, together, named);
                assert!(u128::from(one) * u128::from(together) <= u128::from(fuel));
                assert!(one == 0 || one < fuel);
            }
        }
    }
}

#[test]
fn spawns_stop_at_depth_zero_and_at_the_live_limit() {
    let (held, _, v) = child(root(10, 0), 5, 5, 8);
    assert_eq!((v, held), (Verdict::NoDepth, root(10, 0)));
    let mut parent = root(100, 2);
    for _ in 0..3 {
        parent = child(parent, 1, 1, 3).0;
    }
    let (same, _, v) = child(parent, 1, 1, 3);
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
    let (held, kid, _) = child(root(10, 2), 6, 9, 8);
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
    for asked in [4, 4, 1] {
        let (held, kid, _) = child(parent, asked, asked, 8);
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
