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
        commit: false,
        ask: on,
    }
}

#[test]
fn admission_laws_over_every_input() {
    for worker in [Worker::ReadOnly, Worker::Writer] {
        for held_bits in 0..8u8 {
            let (shell, held_write, held_net) =
                (held_bits & 1 != 0, held_bits & 2 != 0, held_bits & 4 != 0);
            let held = Grants {
                shell,
                write: held_write,
                network: held_net,
                ..all(false)
            };
            for contained in [Fact::Met, Fact::Unmet, Fact::Unknown] {
                for ask_bits in 0..16u8 {
                    let asked = Reach {
                        write: ask_bits & 1 != 0,
                        network: ask_bits & 2 != 0,
                        folders: ask_bits & 4 != 0,
                        outside: ask_bits & 8 != 0,
                    };
                    for yes in 0..16u8 {
                        let approved = Approved {
                            write: yes & 1 != 0,
                            network: yes & 2 != 0,
                            folders: yes & 4 != 0,
                            outside: yes & 8 != 0,
                        };
                        let got = admit(worker, held, contained, asked, approved);
                        let inputs = (worker, held, contained, asked, approved);
                        assert!(lawful(got, inputs), "{got:?} for {inputs:?}");
                    }
                }
            }
        }
    }
}

/// Whether an admission is exactly what the laws allow for these inputs.
fn lawful(got: Admission, (worker, held, contained, asked, approved): Inputs) -> bool {
    let allowed = worker == Worker::Writer
        && held.shell
        && if asked.outside {
            approved.outside
        } else {
            (!asked.write || held.write || approved.write)
                && (!asked.network || held.network || approved.network)
                && (!asked.folders || approved.folders)
                && contained == Fact::Met
        };
    let Admission::Run {
        write,
        network,
        folders,
        contained: k,
    } = got
    else {
        return !allowed;
    };
    let reach = if asked.outside {
        (true, true, asked.folders)
    } else {
        (asked.write, asked.network, asked.folders)
    };
    allowed
        && (write, network, folders) == reach
        && (k || (asked.outside && approved.outside))
        && (asked.outside || (k && contained == Fact::Met))
}

type Inputs = (Worker, Grants, Fact, Reach, Approved);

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

#[test]
fn a_gate_plan_over_every_input() {
    for door in [Door::Agent, Door::Cli] {
        for bits in 0..16u8 {
            let (available, declared, network, approved) =
                (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
            let plan = gate_plan(door, available, declared, network, approved);
            if door == Door::Agent {
                assert_ne!(plan, Plan::Open);
            }
            match plan {
                Plan::Open => {
                    assert_eq!(door, Door::Cli);
                    assert!(!declared || !available);
                }
                Plan::Contained { network: on } => {
                    assert!(declared && available);
                    assert_eq!(on, network);
                    assert!(!on || door == Door::Cli || approved);
                }
                Plan::Refused(_) => assert_eq!(door, Door::Agent),
            }
        }
    }
    assert_eq!(
        gate_plan(Door::Agent, true, true, true, false),
        Plan::Refused(Shut::Network)
    );
    assert_eq!(
        gate_plan(Door::Agent, false, false, false, false),
        Plan::Refused(Shut::Undeclared)
    );
}

/// A covered work folder is the tree (#1292): writing there needs write,
/// and no other rung is cleared.
#[test]
fn a_work_folder_is_the_tree() {
    let asked = Reach {
        write: false,
        network: true,
        folders: true,
        outside: false,
    };
    assert_eq!(with_work(asked, false, true), asked);
    let tree = Reach {
        write: true,
        folders: false,
        ..asked
    };
    assert_eq!(with_work(asked, true, true), tree);
    assert_eq!(
        with_work(asked, true, false),
        Reach {
            folders: false,
            ..asked
        }
    );
    let outside = Reach {
        outside: true,
        ..asked
    };
    assert!(with_work(outside, true, true).outside);
}
