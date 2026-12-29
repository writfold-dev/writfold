//! Every change list up to length four, and gate credit.
use super::*;
use alloc::vec::Vec;

fn lists(n: usize) -> Vec<Vec<Landed>> {
    let mut out = Vec::from([Vec::new()]);
    let mut layer = Vec::from([Vec::new()]);
    for _ in 0..n {
        let mut next = Vec::new();
        for l in &layer {
            for p in [
                Landed::Granted,
                Landed::Outside,
                Landed::Reserved,
                Landed::Unguarded,
            ] {
                let mut v: Vec<Landed> = l.clone();
                v.push(p);
                next.push(v);
            }
        }
        out.extend(next.iter().cloned());
        layer = next;
    }
    out
}

#[test]
fn attribution_over_every_short_list() {
    for changes in lists(4) {
        for (complete, write, contained) in (0..8).map(|n| (n & 1 != 0, n & 2 != 0, n & 4 != 0)) {
            // What containment binds read-only, the command did not change.
            let mine: Vec<Landed> = (changes.iter().copied())
                .filter(|p| match p {
                    Landed::Unguarded => true,
                    Landed::Reserved => !contained,
                    Landed::Granted | Landed::Outside => !contained || write,
                })
                .collect();
            let bad = contained && mine.iter().any(|p| *p != Landed::Granted || !write);
            let own = if bad {
                Attribution::Violation
            } else if !complete {
                Attribution::Unknown
            } else if mine.is_empty() {
                Attribution::Clean
            } else if contained {
                Attribution::Changed(mine.len())
            } else {
                Attribution::Beside(mine.len())
            };
            let expected = Attributed {
                own,
                elsewhere: changes.len() - mine.len(),
            };
            let ran = if contained { Ran::Contained } else { Ran::Open };
            assert_eq!(attribute(&changes, complete, write, ran), expected);
        }
    }
}

#[test]
fn only_the_gate_credits() {
    assert!(credits(Producer::Gate));
    assert!(!credits(Producer::Command));
    assert!(!credits(Producer::Tool));
}
