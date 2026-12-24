//! When an ended task starts a turn (#989): what the engine hands
//! `native::task::wakes`, and what a woken turn carries.
use super::told::{Waiting, waiting};
use super::*;
use crate::event::{Setup, View};
use crate::standings::{Standings, Tasks};
use writfold_core::guard::Decision;

const MAIN: AgentId = AgentId::MAIN;

/// End the main agent's turn as the model does.
fn finish(at: &mut Waiting) {
    at.send(Event::ModelDone { agent: MAIN });
    at.pass();
}

fn requests(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request { released, .. } => Some(format!("{released:?}")),
            _ => None,
        })
        .collect()
}

/// Wake, and what the request it made carries.
fn wake(at: &mut Waiting) -> Vec<String> {
    let mut out = at.fact(TaskFact::Wake);
    out.extend(at.pass());
    requests(&out)
}

/// Start another command and end the turn; the command ends at rest.
fn ends_at_rest(at: &mut Waiting, id: u64) {
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = r#"{"background":true}"#.into();
    let call = at.calls(vec![run])[0];
    at.fact(TaskFact::Start {
        call,
        contained: true,
        ignored: Vec::new(),
        bounds: Bounds::default(),
    });
    at.returned(call);
    finish(at);
    exit(at, id);
}

fn exit(at: &mut Waiting, id: u64) {
    at.fact(TaskFact::Exited {
        id,
        code: 0,
        whole: true,
        ran_s: 192,
        lines: 96,
    });
}

fn configured(at: &mut Waiting, tasks: Tasks, no_operator: bool) {
    at.send(Event::Configure(Box::new(Setup {
        standings: Standings {
            tasks,
            ..Standings::default()
        },
        own_trees: false,
        no_operator,
    })));
}

#[test]
fn a_woken_turn_carries_the_note_and_nothing_of_the_operators() {
    let mut at = waiting();
    assert!(wake(&mut at).is_empty(), "woken in the middle of a turn");
    finish(&mut at);
    let sent = wake(&mut at);
    assert_eq!(sent.len(), 1, "{sent:?}");
    let request = sent.join("\n");
    assert!(
        request.contains("task 1 ended: exit 0 after 1 s · 1 line · read: task"),
        "{request}"
    );
    assert!(!request.contains("Prompt"), "{request}");
    assert!(at.engine.tasks()[0].task.told);
    finish(&mut at);
    assert!(wake(&mut at).is_empty(), "a told end woke again");
}

#[test]
fn an_end_never_wakes_headless_switched_off_or_after_a_stop_or_a_failure() {
    let off = Tasks {
        wake: false,
        ..Tasks::default()
    };
    for (tasks, no_operator) in [(off, false), (Tasks::default(), true)] {
        let mut at = waiting();
        configured(&mut at, tasks, no_operator);
        finish(&mut at);
        assert!(!at.engine.wake_due(), "{tasks:?} {no_operator}");
        assert!(wake(&mut at).is_empty());
    }
    let stop = Event::Interrupt { agent: MAIN };
    let failure = Event::ModelFailed {
        agent: MAIN,
        reason: "gone".into(),
    };
    for end in [stop, failure] {
        let mut at = waiting();
        at.send(end);
        assert!(wake(&mut at).is_empty(), "{:?}", at.engine.phase(MAIN));
        // The note goes with what the operator sends next.
        at.send(Event::Prompt {
            agent: MAIN,
            text: "again".into(),
        });
        let sent = requests(&at.pass());
        assert!(
            sent.iter().any(|one| one.contains("task 1 ended")),
            "{sent:?}"
        );
    }
}

#[test]
fn three_wakes_follow_the_operators_last_prompt_and_no_fourth() {
    let mut at = waiting();
    finish(&mut at);
    for id in 2..=4 {
        assert_eq!(wake(&mut at).len(), 1, "no wake before task {id}");
        ends_at_rest(&mut at, id);
    }
    assert!(wake(&mut at).is_empty(), "a fourth wake");
    at.send(Event::Prompt {
        agent: MAIN,
        text: "on".into(),
    });
    at.pass();
    ends_at_rest(&mut at, 5);
    assert_eq!(wake(&mut at).len(), 1, "the prompt counts them again");
}

/// Resume, and what the operator's next prompt carries.
fn resumed(at: &mut Waiting) -> String {
    for event in crate::replay::close(&at.engine) {
        at.send(event);
    }
    assert!(wake(at).is_empty(), "a resume woke");
    at.send(Event::Prompt {
        agent: MAIN,
        text: "again".into(),
    });
    requests(&at.pass()).join("\n")
}

#[test]
fn a_resumed_session_says_what_was_lost_with_the_next_request_and_does_not_wake() {
    // An end never said, of a session that was at rest: its output is gone.
    let mut at = waiting();
    finish(&mut at);
    let sent = resumed(&mut at);
    assert!(sent.contains("task 1 ended: exit 0"), "{sent}");
    assert!(!sent.contains("read: task"), "{sent}");

    // A task that still ran.
    let mut at = waiting();
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = r#"{"background":true}"#.into();
    let call = at.calls(vec![run])[0];
    at.fact(TaskFact::Start {
        call,
        contained: true,
        ignored: Vec::new(),
        bounds: Bounds::default(),
    });
    at.returned(call);
    finish(&mut at);
    let sent = resumed(&mut at);
    assert!(
        sent.contains("was running when the session ended. It is not running now."),
        "{sent}"
    );
}

/// A child's tasks end with it, and its report names each.
#[test]
fn a_childs_report_names_the_tasks_that_ended_with_it() {
    let mut at = waiting();
    let child = AgentId(1);
    let mut spawn = run_call(Kind::Spawn, &mut Rng(1));
    spawn.subject = "helper".into();
    at.calls(vec![spawn]);
    while !at.outside.consults.is_empty() {
        at.pass();
    }
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = r#"{"background":true}"#.into();
    at.outside.running.clear();
    at.send(Event::ModelCalls {
        agent: child,
        calls: vec![run],
    });
    at.pass();
    let running = at.outside.running.clone();
    assert_eq!(running.len(), 1, "the child's call did not run");
    at.fact(TaskFact::Start {
        call: running[0],
        contained: true,
        ignored: Vec::new(),
        bounds: Bounds::default(),
    });
    at.returned(running[0]);
    let mut out = at.send(Event::ModelDone { agent: child });
    out.extend(at.pass());
    out.extend(at.send(Event::Counted {
        agent: child,
        tally: Default::default(),
    }));
    out.extend(at.pass());
    let sent = requests(&out).join("\n");
    assert!(sent.contains("task 2 ended: its agent ended"), "{sent}");
    let told = |held: &crate::engine::tasks::Held| held.task.told;
    assert!(at.engine.tasks().iter().skip(1).all(told));
}

#[test]
fn a_site_that_refuses_a_woken_turn_leaves_the_note_and_is_not_asked_again() {
    let mut at = waiting();
    finish(&mut at);
    let mut out = at.fact(TaskFact::Wake);
    for (agent, site, consult, call) in std::mem::take(&mut at.outside.consults) {
        out.extend(at.send(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict {
                decision: Decision::Deny,
                ..Verdict::pass()
            },
        }));
    }
    let said = out.iter().any(|command| {
        matches!(
            command,
            Command::Show(View::Refused { .. } | View::Notice { .. })
        )
    });
    assert!(!said, "{out:?}");
    assert!(requests(&out).is_empty(), "{out:?}");
    assert!(!at.engine.tasks()[0].task.told);
    assert!(!at.engine.wake_due(), "it would loop");
    assert!(wake(&mut at).is_empty());
    at.send(Event::Prompt {
        agent: MAIN,
        text: "again".into(),
    });
    let sent = requests(&at.pass()).join("\n");
    assert!(sent.contains("task 1 ended: exit 0"), "{sent}");
}

#[test]
fn a_woken_turn_is_shown_as_working_so_that_it_can_be_stopped() {
    let mut at = waiting();
    finish(&mut at);
    let mut out = at.fact(TaskFact::Wake);
    out.extend(at.pass());
    let working = out.iter().any(|command| {
        matches!(command, Command::Show(View::AgentStatus { agent, .. }) if *agent == MAIN)
    });
    assert!(working, "{out:?}");
}
