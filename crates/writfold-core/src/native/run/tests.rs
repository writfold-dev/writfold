//! Every admission input and every change list up to length four.
use super::*;
use alloc::vec::Vec;

fn all(on: bool) -> Grants {
    Grants {
        read: on,
        write: on,
        shell: on,
        network: on,
        kb: on,
        gate: on,
        plan: on,
        skill: on,
        spawn: on,
        mail: on,
        deliver: on,
        publish: on,
    }
}

#[test]
fn admission_laws_over_every_input() {
    for worker in [Worker::ReadOnly, Worker::Writer] {
        for shell in [false, true] {
            for held_write in [false, true] {
                for held_net in [false, true] {
                    let held = Grants {
                        shell,
                        write: held_write,
                        network: held_net,
                        ..all(false)
                    };
                    for contained in [Fact::Met, Fact::Unmet, Fact::Unknown] {
                        for policy in [
                            Uncontained::Refuse,
                            Uncontained::Grant(false),
                            Uncontained::Grant(true),
                        ] {
                            for write in [false, true] {
                                for network in [false, true] {
                                    let got =
                                        admit(worker, held, contained, policy, write, network);
                                    if let Admission::Run {
                                        write: w,
                                        network: n,
                                        contained: c,
                                    } = got
                                    {
                                        assert_eq!(worker, Worker::Writer);
                                        assert!(shell && (!w || held_write) && (!n || held_net));
                                        assert_eq!((w, n), (write, network));
                                        assert_eq!(c, contained == Fact::Met);
                                        if !c {
                                            assert_eq!(policy, Uncontained::Grant(true));
                                        }
                                    } else {
                                        let ok = worker == Worker::Writer
                                            && shell
                                            && (!write || held_write)
                                            && (!network || held_net)
                                            && (contained == Fact::Met
                                                || policy == Uncontained::Grant(true));
                                        assert!(!ok);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn lists(n: usize) -> Vec<Vec<Landed>> {
    let mut out = Vec::from([Vec::new()]);
    let mut layer = Vec::from([Vec::new()]);
    for _ in 0..n {
        let mut next = Vec::new();
        for l in &layer {
            for p in [Landed::Granted, Landed::Outside, Landed::Reserved] {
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
        for complete in [false, true] {
            for write in [false, true] {
                let bad = changes.iter().any(|p| *p != Landed::Granted || !write);
                let expected = if bad {
                    Attribution::Violation
                } else if !complete {
                    Attribution::Unknown
                } else if changes.is_empty() {
                    Attribution::Clean
                } else {
                    Attribution::Changed(changes.len())
                };
                assert_eq!(attribute(&changes, complete, write), expected);
            }
        }
    }
}

#[test]
fn only_the_gate_credits() {
    assert!(credits(Producer::Gate));
    assert!(!credits(Producer::Command));
    assert!(!credits(Producer::Tool));
}
