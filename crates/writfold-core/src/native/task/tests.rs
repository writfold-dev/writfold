use super::*;

const RUNNING: Task = Task {
    id: 1,
    owner: 7,
    state: State::Running,
    told: false,
};

fn asked() -> Asked {
    Asked {
        worker: Worker::Writer,
        held: Grants {
            read: true,
            write: true,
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
        },
        contained: Fact::Met,
        reach: Reach {
            write: true,
            network: false,
            folders: false,
            outside: false,
        },
        approved: Approved {
            write: false,
            network: false,
            folders: false,
            outside: false,
        },
    }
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
    let second = Start::Started {
        id: 2,
        writable: folders[..FOLDERS].to_vec(),
        network: false,
    };
    assert_eq!(start(asked(), &[], &folders, &one, PLACE), second);
    let two = [RUNNING, Task { id: 2, ..RUNNING }];
    assert_eq!(
        start(asked(), &[], &[], &two, PLACE),
        Start::Refused(Refusal::AgentFull)
    );
    let ended = Place {
        owner_live: false,
        ..PLACE
    };
    assert_eq!(
        start(asked(), &[], &[], &[], ended),
        Start::Refused(Refusal::OwnerEnded)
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
fn only_a_quiet_terminal_is_woken() {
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
    let third = Quiet {
        wakes: counted(2, false),
        ..quiet
    };
    assert!(!wakes(ended, third));
    let driven = Quiet {
        sitting: Sitting::Driven,
        ..quiet
    };
    assert!(!wakes(ended, driven));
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
