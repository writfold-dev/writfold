//! Every pair of grant sets over every effect: the laws in the module
//! documentation, checked exhaustively (2^10 x 2^10 pairs is too many, so
//! each field is checked independently and the record built from bits).
use super::*;

const EFFECTS: [Effect; 14] = [
    Effect::Read,
    Effect::Write,
    Effect::Shell,
    Effect::Network,
    Effect::Kb,
    Effect::Gate,
    Effect::Plan,
    Effect::Skill,
    Effect::Spawn,
    Effect::Mail,
    Effect::Deliver,
    Effect::Publish,
    Effect::Commit,
    Effect::Ask,
];

fn of(bits: u16) -> Grants {
    let b = |i: u16| bits & (1 << i) != 0;
    Grants {
        read: b(0),
        write: b(1),
        shell: b(2),
        network: b(3),
        kb: b(4),
        gate: b(5),
        plan: b(6),
        skill: b(7),
        spawn: b(8),
        mail: b(9),
        deliver: b(10),
        publish: b(11),
        commit: b(12),
        ask: b(13),
    }
}

#[test]
fn each_effect_reads_its_own_field() {
    for (i, e) in EFFECTS.iter().enumerate() {
        for bits in 0..16384u16 {
            assert_eq!(allows(of(bits), *e), bits & (1 << i) != 0);
        }
    }
}

#[test]
fn a_child_never_exceeds_its_parent_or_its_ask() {
    for parent in (0..16384u16).step_by(7) {
        for asked in (0..16384u16).step_by(5) {
            let (p, a) = (of(parent), of(asked));
            match child(p, a) {
                None => assert!(!p.spawn),
                Some(c) => {
                    for e in EFFECTS {
                        assert_eq!(allows(c, e), allows(p, e) && allows(a, e));
                    }
                }
            }
        }
    }
}

#[test]
fn the_plan_is_lent_never_copied_and_returns_once() {
    for parent in (0..16384u16).step_by(3) {
        for asked in (0..16384u16).step_by(11) {
            let (p, a) = (of(parent), of(asked));
            let Some((kept, kid)) = lend(p, a) else {
                assert!(!p.spawn);
                continue;
            };
            assert!(!(kept.plan && kid.plan), "two holders");
            assert!(!kid.plan || (a.plan && p.plan));
            for e in EFFECTS {
                assert!(!allows(kept, e) || allows(p, e));
                assert!(!allows(kid, e) || (allows(p, e) && allows(a, e)));
            }
            // Nothing but the plan moves, and it comes back.
            let back = give_back(kept, kid);
            assert_eq!(back, p);
        }
    }
}

#[test]
fn a_call_is_denied_unless_its_effect_is_held() {
    for bits in (0..16384u16).step_by(13) {
        for e in EFFECTS {
            let held = of(bits);
            for site in [Decision::Pass, Decision::Ask, Decision::Deny] {
                let got = within(site, held, e);
                assert_eq!(
                    got,
                    if allows(held, e) {
                        site
                    } else {
                        Decision::Deny
                    }
                );
            }
        }
    }
}

#[test]
fn kb_is_three_effects() {
    assert_eq!(effect_of(Class::Kb, Verb::Read), Effect::Kb);
    assert_eq!(effect_of(Class::Kb, Verb::Gate), Effect::Gate);
    assert_eq!(effect_of(Class::Kb, Verb::Plan), Effect::Plan);
    assert_eq!(effect_of(Class::Read, Verb::Plan), Effect::Read);
    assert_eq!(effect_of(Class::Spawn, Verb::Gate), Effect::Spawn);
}

#[test]
fn an_askable_set_narrows_like_grants_and_a_request_outside_it_is_denied() {
    for parent in (0..16384u16).step_by(37) {
        for mine in (0..16384u16).step_by(41) {
            for asked in (0..16384u16).step_by(43) {
                let (p, mine, a) = (of(parent), of(mine), of(asked));
                match askable_child(p, mine, a) {
                    None => assert!(!p.spawn),
                    Some(c) => {
                        for e in EFFECTS {
                            assert_eq!(allows(c, e), allows(mine, e) && allows(a, e));
                        }
                    }
                }
            }
        }
    }
    for bits in (0..16384u16).step_by(13) {
        for e in EFFECTS {
            for site in [Decision::Pass, Decision::Ask, Decision::Deny] {
                let got = request_within(site, of(bits), e);
                assert_eq!(
                    got,
                    if allows(of(bits), e) {
                        site
                    } else {
                        Decision::Deny
                    }
                );
            }
        }
    }
}

#[test]
fn an_ask_call_needs_the_ask_effect() {
    let none = of(0);
    assert_eq!(
        within(Decision::Pass, none, effect_of(Class::Ask, Verb::Read)),
        Decision::Deny
    );
    let some = Grants { ask: true, ..none };
    assert_eq!(
        within(Decision::Pass, some, effect_of(Class::Ask, Verb::Read)),
        Decision::Pass
    );
}
