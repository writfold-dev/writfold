use super::*;
use crate::native::authority::{Act, At};
use alloc::vec;

const RUNNING: Task = Task {
    id: 1,
    owner: 7,
    kind: Kind::Task,
    state: State::Running,
    told: false,
    marked: true,
    attended: false,
};

fn held_write() -> Vec<Effect> {
    vec![
        Effect {
            act: Act::Run,
            at: At::Tree,
            name: Vec::new(),
            call: 1,
        },
        Effect {
            act: Act::Write,
            at: At::Tree,
            name: Vec::new(),
            call: 1,
        },
    ]
}

fn held_free() -> Vec<Effect> {
    vec![Effect {
        act: Act::Run,
        at: At::Guarded,
        name: Vec::new(),
        call: 1,
    }]
}

const PLACE: Place = Place {
    owner: 7,
    owner_live: true,
    session_live: true,
    limits: Limits {
        session: 4,
        agent: 2,
    },
};

#[test]
fn the_first_end_stands() {
    let stopped = apply(
        RUNNING,
        Event::Stop {
            id: 1,
            by: Stopper::Operator,
        },
    );
    let after = apply(
        stopped,
        Event::Exit {
            id: 1,
            code: 137,
            whole: true,
        },
    );
    assert_eq!(after.state, State::Ended(How::Stopped(Stopper::Operator)));
    assert!(!takes(after));
    assert_eq!(apply(RUNNING, Event::OwnerEnded(8)), RUNNING);
}

#[test]
fn a_start_is_numbered_and_bounded() {
    let folders: [u64; 20] = core::array::from_fn(|i| i as u64);
    let one = [RUNNING];
    let second = Launch::Started {
        id: 2,
        contained: true,
        writable: folders[..FOLDERS].to_vec(),
        network: false,
    };
    assert_eq!(
        start(&held_write(), None, Fact::Met, &folders, &one, PLACE),
        second
    );
    let two = [RUNNING, Task { id: 2, ..RUNNING }];
    assert_eq!(
        start(&held_write(), None, Fact::Met, &[], &two, PLACE),
        Launch::Refused(Refusal::AgentFull)
    );
    let ended = Place {
        owner_live: false,
        ..PLACE
    };
    assert_eq!(
        start(&held_write(), None, Fact::Met, &[], &[], ended),
        Launch::Refused(Refusal::OwnerEnded)
    );
}

#[test]
fn uncontained_start_needs_open_mode_not_answer() {
    assert_eq!(
        start(
            &held_free(),
            Some(By::Mode(Mode::Open)),
            Fact::Unmet,
            &[1, 2],
            &[],
            PLACE
        ),
        Launch::Started {
            id: 1,
            contained: false,
            writable: Vec::new(),
            network: true,
        }
    );
    assert_eq!(
        start(
            &held_free(),
            Some(By::Answer(1)),
            Fact::Met,
            &[],
            &[],
            PLACE
        ),
        Launch::Refused(Refusal::Outside)
    );
    assert_eq!(
        start(&held_free(), None, Fact::Met, &[], &[], PLACE),
        Launch::Refused(Refusal::Outside)
    );
}

#[test]
fn beyond_write_folder_is_refused() {
    let mut held = held_write();
    held.push(Effect {
        act: Act::Write,
        at: At::Beyond,
        name: vec![9],
        call: 1,
    });
    assert_eq!(
        start(&held, None, Fact::Met, &[], &[], PLACE),
        Launch::Refused(Refusal::Writes)
    );
}

#[test]
fn an_end_is_told_once_and_a_lost_task_is_not_done() {
    let lost = resumed(RUNNING, false);
    assert_eq!((lost.state, lost.owner), (State::Ended(How::Lost), MAIN));
    assert!(due(lost, MAIN));
    assert!(!due(noted(lost, MAIN), MAIN));
}

#[test]
fn only_a_marked_quiet_terminal_is_woken_and_attended_is_free() {
    let quiet = Quiet {
        sitting: Sitting::Terminal,
        idle: true,
        last: Last::ByItself,
        wakes: 2,
        limit: 3,
        on: true,
    };
    let ended = resumed(RUNNING, false);
    assert!(wakes(ended, quiet));
    assert!(counts_wake(ended));
    let unmarked = Task {
        marked: false,
        ..ended
    };
    assert!(!wakes(unmarked, quiet));
    let third = Quiet {
        wakes: counted(2, false, counts_wake(ended)),
        ..quiet
    };
    assert!(!wakes(ended, third));
    let attended = Task {
        attended: true,
        ..ended
    };
    assert!(!counts_wake(attended));
    assert!(wakes(attended, third));
    assert_eq!(counted(3, false, counts_wake(attended)), 3);
    assert_eq!(counted(3, true, true), 0);
    let driven = Quiet {
        sitting: Sitting::Driven,
        ..quiet
    };
    assert!(!wakes(ended, driven));
}

#[test]
fn kind_is_preserved_and_changes_no_decision() {
    for kind in [Kind::Task, Kind::Child, Kind::Question] {
        let t = Task { kind, ..RUNNING };
        let ended = apply(
            t,
            Event::Exit {
                id: t.id,
                code: 0,
                whole: true,
            },
        );
        assert_eq!(ended.kind, kind);
        assert_eq!(noted(ended, t.owner).kind, kind);
        assert_eq!(resumed(t, false).kind, kind);
        assert!(!takes(ended));
    }
}

/// A start that failed ends the task once: the exit of a process that did
/// come up after all changes nothing, and nothing is woken.
#[test]
fn an_exit_after_a_start_that_failed_changes_nothing() {
    let failed = apply(RUNNING, Event::NotStarted { id: RUNNING.id });
    assert_eq!(failed.state, State::Ended(How::NotStarted));
    assert!(!takes(failed) && !failed.told);
    let exit = Event::Exit {
        id: RUNNING.id,
        code: 0,
        whole: true,
    };
    assert_eq!(apply(failed, exit), failed);
    let quiet = Quiet {
        sitting: Sitting::Terminal,
        idle: true,
        last: Last::ByItself,
        wakes: 0,
        limit: 3,
        on: true,
    };
    assert!(!wakes(resumed(failed, false), quiet));
}

/// The operator knows what they stopped: its note waits for their prompt.
/// An agent's stop of a task still untold is an end like any other.
#[test]
fn a_task_the_operator_stopped_wakes_nobody() {
    let quiet = Quiet {
        sitting: Sitting::Terminal,
        idle: true,
        last: Last::ByItself,
        wakes: 0,
        limit: 3,
        on: true,
    };
    // A child's task left to the main agent, so that a wake is possible.
    let stopped = |by| {
        let event = Event::Stop { id: RUNNING.id, by };
        resumed(apply(RUNNING, event), false)
    };
    let by_operator = stopped(Stopper::Operator);
    assert!(due(by_operator, MAIN) && !wakes(by_operator, quiet));
    assert!(wakes(stopped(Stopper::Agent(MAIN)), quiet));
}
