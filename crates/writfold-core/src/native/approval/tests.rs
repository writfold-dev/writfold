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
const ANSWERS: [Option<Answer>; 4] = [
    None,
    Some(Answer::Once),
    Some(Answer::Session),
    Some(Answer::Refuse),
];

fn standing_rank(s: Standing) -> u8 {
    match s {
        Standing::Held => 0,
        Standing::Ask => 1,
        Standing::Off => 2,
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
                    assert!(standing_rank(loose) <= standing_rank(tight));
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
fn an_approval_never_clears_a_step_and_only_being_met_does() {
    for a in ANSWERS {
        for step in [Owed::Clear, Owed::Owing, Owed::Passed] {
            let got = approve(step, a);
            assert_eq!(settled(got), settled(step));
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

#[test]
fn only_a_folder_read_that_holds_no_sign_in_may_have_an_answer_for_the_session() {
    for (write, secret) in [(false, false), (true, false), (false, true), (true, true)] {
        let folder = Folder {
            path: alloc::vec![1],
            write,
            secret,
        };
        assert_eq!(grantable(&folder), !write && !secret);
    }
}
