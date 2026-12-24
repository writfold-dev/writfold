//! Every input of the approval kernels, against the laws in the module
//! documentation (the Lean theorems hold for every length and word).
use super::*;

const MODES: [Mode; 4] = [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open];
const CLASSES: [Class; 6] = [
    Class::Observe,
    Class::Change,
    Class::Commit,
    Class::Reach,
    Class::Outside,
    Class::Guarded,
];
const WORDS: [Option<Standing>; 4] = [
    None,
    Some(Standing::Held),
    Some(Standing::Ask),
    Some(Standing::Off),
];
const DECISIONS: [Decision; 3] = [Decision::Pass, Decision::Ask, Decision::Deny];
const ANSWERS: [Option<Answer>; 4] = [
    None,
    Some(Answer::Once),
    Some(Answer::Session),
    Some(Answer::Refuse),
];

fn strictness(d: Decision) -> u8 {
    match d {
        Decision::Pass => 0,
        Decision::Ask => 1,
        Decision::Deny => 2,
    }
}

#[test]
fn every_mode_keeps_what_a_file_turns_off_and_what_it_says_asks() {
    for mode in MODES {
        for class in CLASSES {
            assert_eq!(standing(mode, class, Some(Standing::Off)), Standing::Off);
            let asks = standing(mode, class, Some(Standing::Ask));
            if mode == Mode::Open {
                assert_eq!(asks, Standing::Held);
            } else {
                assert_eq!(asks, Standing::Ask);
            }
        }
    }
}

#[test]
fn what_passes_in_a_mode_passes_in_a_looser_one() {
    for (at, tighter) in MODES.iter().enumerate() {
        for looser in MODES.iter().skip(at) {
            for class in CLASSES {
                for declared in WORDS {
                    let tight = standing(*tighter, class, declared);
                    let loose = standing(*looser, class, declared);
                    assert!(strictness(decision(loose)) <= strictness(decision(tight)));
                }
            }
        }
    }
}

/// The RFC's table where no file says a word, a column a mode.
#[test]
fn a_mode_supplies_the_word_no_file_says() {
    use Standing::{Ask, Held};
    let rows = [
        (Class::Observe, [Held, Held, Held, Held]),
        (Class::Change, [Ask, Held, Held, Held]),
        (Class::Commit, [Ask, Ask, Held, Held]),
        (Class::Reach, [Ask, Ask, Ask, Held]),
        (Class::Outside, [Ask, Ask, Ask, Held]),
        (Class::Guarded, [Ask, Ask, Ask, Held]),
    ];
    for (class, row) in rows {
        for (mode, want) in MODES.iter().zip(row) {
            assert_eq!(standing(*mode, class, None), want, "{mode:?} {class:?}");
        }
    }
}

#[test]
fn a_file_cannot_hold_leaving_the_sandbox_short_of_open() {
    for class in [Class::Outside, Class::Guarded] {
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow] {
            assert_eq!(standing(mode, class, Some(Standing::Held)), Standing::Ask);
        }
    }
}

#[test]
fn a_projects_word_only_narrows() {
    for project in [None, Some(Standing::Ask), Some(Standing::Off)] {
        for operator in WORDS {
            for mode in MODES {
                for class in CLASSES {
                    let with = standing(mode, class, worded(project, operator));
                    let without = standing(mode, class, operator);
                    assert!(strictness(decision(with)) >= strictness(decision(without)));
                }
            }
        }
    }
}

#[test]
fn need_passes_only_when_the_site_and_every_effect_pass() {
    let lists: [&[Standing]; 5] = [
        &[],
        &[Standing::Held],
        &[Standing::Held, Standing::Held],
        &[Standing::Held, Standing::Ask],
        &[Standing::Off, Standing::Held],
    ];
    for site in DECISIONS {
        for list in lists {
            for present in [false, true] {
                let got = need(site, list, present);
                let held = list.iter().all(|s| *s == Standing::Held);
                assert_eq!(got == Decision::Pass, site == Decision::Pass && held);
                if site == Decision::Deny {
                    assert_eq!(got, Decision::Deny);
                }
                if !present {
                    assert_ne!(got, Decision::Ask);
                }
            }
        }
    }
}

#[test]
fn an_answer_passes_only_an_ask_and_only_by_once_or_session() {
    for d in DECISIONS {
        for a in ANSWERS {
            let got = settle(d, a);
            if d == Decision::Deny {
                assert_eq!(got, Decision::Deny);
            }
            let approved = matches!(a, Some(Answer::Once | Answer::Session));
            assert_eq!(
                d == Decision::Ask && got == Decision::Pass,
                d == Decision::Ask && approved
            );
        }
    }
}

#[test]
fn a_session_approval_covers_a_word_prefix_of_the_same_reach() {
    let argv: &[u64] = &[1, 2, 3];
    assert!(covers(Reach::Network, &[1, 2], Reach::Network, Some(argv)));
    assert!(covers(Reach::Network, argv, Reach::Network, Some(argv)));
    assert!(!covers(
        Reach::Network,
        &[1, 2, 3, 4],
        Reach::Network,
        Some(argv)
    ));
    assert!(!covers(Reach::Network, &[2, 3], Reach::Network, Some(argv)));
    assert!(!covers(Reach::Network, &[], Reach::Network, Some(argv)));
    assert!(!covers(Reach::Network, &[1, 2], Reach::Outside, Some(argv)));
    assert!(!covers(Reach::Outside, &[1, 2], Reach::Network, Some(argv)));
    assert!(!covers(Reach::Network, &[1, 2], Reach::Network, None));
}

#[test]
fn an_approval_never_clears_a_step_and_only_being_met_does() {
    for a in ANSWERS {
        for step in [Owed::Clear, Owed::Owing, Owed::Passed] {
            let got = approve(step, a);
            assert_eq!(settled(got), settled(step));
        }
        for met in [false, true] {
            assert_eq!(met_after(met, a), met);
        }
    }
    assert_eq!(approve(Owed::Owing, Some(Answer::Once)), Owed::Passed);
    assert_eq!(renew(Owed::Passed, false), Owed::Passed);
    assert_eq!(renew(Owed::Passed, true), Owed::Clear);
    assert!(!settled(Owed::Passed));
}

#[test]
fn the_effective_standing_is_the_stricter_of_the_two() {
    use Standing::{Ask, Held, Off};
    for project in [Held, Ask, Off] {
        for operator in [Held, Ask, Off] {
            let got = effective(project, operator);
            let rank = |s: Standing| match s {
                Held => 0,
                Ask => 1,
                Off => 2,
            };
            assert_eq!(rank(got), rank(project).max(rank(operator)));
        }
    }
    assert_eq!(
        effective(Held, Ask),
        Ask,
        "a project that says nothing changes nothing"
    );
    assert_eq!(
        effective(Ask, Held),
        Ask,
        "a project can narrow what the operator holds"
    );
    assert_eq!(effective(Off, Held), Off);
}

#[test]
fn a_project_file_may_not_declare_held() {
    assert!(!project_ok(Standing::Held));
    assert!(project_ok(Standing::Ask) && project_ok(Standing::Off));
}

fn folder(path: &[u64]) -> Folder {
    Folder {
        path: path.to_vec(),
        write: false,
        secret: false,
    }
}

#[test]
fn approved_folders_cover_what_lies_under_them_read_only() {
    let granted = [alloc::vec![1, 2], alloc::vec![3]];
    let covers = |asked: &[Folder]| covers_folders(&granted, asked);
    assert!(covers(&[folder(&[1, 2])]));
    assert!(covers(&[folder(&[1, 2, 9]), folder(&[3, 4])]));
    assert!(!covers(&[folder(&[1])]), "a parent");
    assert!(!covers(&[folder(&[1, 20])]), "a sibling");
    assert!(!covers(&[folder(&[1, 2]), folder(&[4])]), "one of two");
    assert!(!covers(&[]), "nothing asked");
    for (write, secret) in [(true, false), (false, true)] {
        let asked = Folder {
            write,
            secret,
            ..folder(&[1, 2])
        };
        assert!(!grantable(&asked));
        assert!(!covers(&[asked]));
    }
    assert!(
        !covers_folders(&[Vec::new()], &[folder(&[1])]),
        "no root grant"
    );
}

#[test]
fn hosts_are_covered_by_equality() {
    assert!(covers_hosts(&[1, 2], &[2, 1, 2]));
    assert!(!covers_hosts(&[1, 2], &[3]));
    assert!(!covers_hosts(&[2], &[1]));
    assert!(!covers_hosts(&[1], &[]));
}

#[test]
fn a_declared_prefix_passes_one_plain_argv_only() {
    assert!(declared(&[1, 2], Some(&[1, 2, 3])));
    assert!(!declared(&[1, 2], Some(&[1, 3])));
    assert!(!declared(&[], Some(&[1])));
    assert!(!declared(&[1], None));
}

#[test]
fn a_cover_clears_its_own_rung_and_a_child_gets_what_it_holds() {
    let both = session_rungs(true, true);
    assert!(both.folders && both.network && !both.write && !both.outside);
    assert!(!session_rungs(true, false).network);
    let none = Grants {
        read: false,
        write: false,
        shell: true,
        network: false,
        kb: false,
        gate: false,
        plan: false,
        skill: false,
        spawn: false,
        mail: false,
        deliver: false,
        publish: false,
        commit: false,
        ask: false,
    };
    assert_eq!(child_rungs(none, both), session_rungs(false, false));
    let held = Grants {
        read: true,
        network: true,
        ..none
    };
    assert_eq!(child_rungs(held, both), both);
}
