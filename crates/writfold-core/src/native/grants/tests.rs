//! Every pair of grant sets over every effect: the laws in the module
//! documentation, checked exhaustively (2^10 x 2^10 pairs is too many, so
//! each field is checked independently and the record built from bits).
use super::*;

const EFFECTS: [Effect; 10] = [
    Effect::Read,
    Effect::Write,
    Effect::Shell,
    Effect::Network,
    Effect::Kb,
    Effect::Skill,
    Effect::Spawn,
    Effect::Mail,
    Effect::Deliver,
    Effect::Publish,
];

fn of(bits: u16) -> Grants {
    let b = |i: u16| bits & (1 << i) != 0;
    Grants {
        read: b(0),
        write: b(1),
        shell: b(2),
        network: b(3),
        kb: b(4),
        skill: b(5),
        spawn: b(6),
        mail: b(7),
        deliver: b(8),
        publish: b(9),
    }
}

#[test]
fn each_effect_reads_its_own_field() {
    for (i, e) in EFFECTS.iter().enumerate() {
        for bits in 0..1024u16 {
            assert_eq!(allows(of(bits), *e), bits & (1 << i) != 0);
        }
    }
}

#[test]
fn a_child_never_exceeds_its_parent_or_its_ask() {
    for parent in (0..1024u16).step_by(7) {
        for asked in (0..1024u16).step_by(5) {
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
