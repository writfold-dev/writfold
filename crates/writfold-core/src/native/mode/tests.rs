//! Every input of the mode kernels, against the laws in the module
//! documentation.
use super::*;

const MODES: [Mode; 4] = [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open];
const ASKERS: [Asker; 9] = [
    Asker::Key,
    Asker::Command,
    Asker::Flag,
    Asker::OwnFile,
    Asker::Model,
    Asker::Tool,
    Asker::Child,
    Asker::Project,
    Asker::Peer,
];
const ANSWERS: [Option<OpenAnswer>; 4] = [
    None,
    Some(OpenAnswer::Session),
    Some(OpenAnswer::Keep),
    Some(OpenAnswer::No),
];

/// No mode, or each of them.
fn words() -> [Option<Mode>; 5] {
    let [a, b, c, d] = MODES;
    [None, Some(a), Some(b), Some(c), Some(d)]
}

#[test]
fn the_ceiling_is_the_strictest_of_what_is_said() {
    for folder in words() {
        for project in words() {
            for present in [false, true] {
                let most = ceiling(folder, project, present);
                for said in [folder, project].into_iter().flatten() {
                    assert!(within(most, said));
                }
                assert!(rank(most) <= rank(ceiling(folder, None, present)));
                if !present {
                    assert!(within(most, Mode::Auto));
                }
                if folder.is_none() && project.is_none() && present {
                    assert_eq!(most, Mode::Open);
                }
            }
        }
    }
}

#[test]
fn only_the_operator_switches_and_open_needs_an_unlock() {
    for wanted in MODES {
        for asker in ASKERS {
            for unlocked in [false, true] {
                for answer in ANSWERS {
                    for most in MODES {
                        let got = switch(wanted, asker, unlocked, answer, most);
                        if let Turned::To(mode) = got {
                            assert_eq!(mode, wanted);
                            assert!(operator(asker) && within(mode, most));
                            let yes =
                                matches!(answer, Some(OpenAnswer::Session | OpenAnswer::Keep));
                            assert!(mode != Mode::Open || unlocked || yes);
                        }
                    }
                }
            }
        }
    }
    let ask = |answer| switch(Mode::Open, Asker::Command, false, answer, Mode::Open);
    assert_eq!(ask(None), Turned::Box);
    assert_eq!(ask(Some(OpenAnswer::No)), Turned::Declined);
    assert_eq!(ask(Some(OpenAnswer::Keep)), Turned::To(Mode::Open));
    assert!(keeps(OpenAnswer::Keep) && !keeps(OpenAnswer::Session) && !keeps(OpenAnswer::No));
}

#[test]
fn shift_tab_goes_round_and_never_to_a_locked_or_forbidden_stop() {
    let walk = |open| {
        let mut at = Mode::Confirm;
        [(); 4].map(|()| {
            at = next(at, open, Mode::Open);
            at
        })
    };
    let [confirm, auto, flow, open] = MODES;
    assert_eq!(walk(false), [auto, flow, confirm, auto]);
    assert_eq!(walk(true), [auto, flow, open, confirm]);
    for from in MODES {
        for in_cycle in [false, true] {
            for most in MODES {
                let got = next(from, in_cycle, most);
                assert!(within(got, most));
                assert!(got != Mode::Open || in_cycle);
            }
        }
    }
}

#[test]
fn a_start_and_a_resume_open_only_by_the_flag() {
    for flag in words() {
        for most in MODES {
            for other in words() {
                let got = start(flag, other, most);
                assert!(got.is_none_or(|mode| within(mode, most)));
                assert!(got != Some(Mode::Open) || flag == Some(Mode::Open));
            }
            for was in MODES {
                let got = resume(was, flag, most);
                assert!(got.is_none_or(|mode| within(mode, most)));
                assert!(got != Some(Mode::Open) || flag == Some(Mode::Open));
            }
        }
    }
    assert_eq!(resume(Mode::Open, None, Mode::Open), Some(Mode::Auto));
    assert_eq!(resume(Mode::Flow, None, Mode::Open), Some(Mode::Flow));
    assert_eq!(start(Some(Mode::Open), None, Mode::Flow), None);
    assert_eq!(start(None, Some(Mode::Flow), Mode::Auto), Some(Mode::Auto));
    assert_eq!(start(None, None, Mode::Open), Some(Mode::Auto));
}

#[test]
fn a_child_is_judged_in_its_sessions_mode() {
    for mode in MODES {
        assert_eq!(child_mode(mode), mode);
    }
}
