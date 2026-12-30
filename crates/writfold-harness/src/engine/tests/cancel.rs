//! Cancel reaches the edge (#529): an interrupt of a running call tells the
//! edge to end it, a stopped child's parent reads what is true of the stop,
//! and a call that returned first is not reported as interrupted.
use super::{asked, must, prompted};
use crate::engine::Engine;
use crate::event::{Command, Event, View};
use crate::id::{AgentId, CallId, Consult};
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::Phase;

fn pass(agent: AgentId, site: Site, consult: Consult, call: Option<CallId>) -> Event {
    Event::Verdict {
        agent,
        site,
        consult,
        call,
        verdict: Verdict::pass(),
    }
}

fn wants(agent: AgentId, tool: &str, kind: Kind, subject: &str) -> Event {
    Event::ModelCall {
        agent,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: "task".into(),
    }
}

fn done() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "ok".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// Main's prompt passes; it spawns one child whose prompt passes too.
fn with_child(engine: &mut Engine) -> AgentId {
    let main = AgentId::MAIN;
    let opening = must(prompted(engine), "the prompt was not judged");
    engine.step(pass(main, Site::PromptSubmit, opening, None));
    let judged = must(
        asked(&engine.step(Event::ModelCall {
            agent: main,
            tool: "spawn".into(),
            kind: Kind::Spawn,
            subject: "tester".into(),
            args: r#"{"task":"go","write":true}"#.into(),
        })),
        "the spawn was not judged",
    );
    let started = engine.step(pass(main, Site::SubagentStart, judged, Some(CallId(1))));
    let child = started.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    });
    let child = child.unwrap_or(AgentId::MAIN);
    let opening = must(asked(&started), "the child's prompt was not judged");
    engine.step(pass(child, Site::PromptSubmit, opening, None));
    child
}

/// `agent` runs `subject` as a command and it is running.
fn running(engine: &mut Engine, agent: AgentId, subject: &str) -> CallId {
    let judged = must(
        asked(&engine.step(wants(agent, "run", Kind::Shell, subject))),
        "the command was not judged",
    );
    let judging = engine.phase(agent);
    assert!(matches!(judging, Some(Phase::Judging(..))), "{judging:?}");
    let Some(Phase::Judging(call, _)) = judging else {
        return CallId(0);
    };
    engine.step(pass(agent, Site::PreTool, judged, Some(call)));
    assert_eq!(engine.phase(agent), Some(Phase::Running(call)));
    call
}

fn cancelled(commands: &[Command]) -> Vec<CallId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Cancel { call } => Some(call.id),
            _ => None,
        })
        .collect()
}

#[test]
fn stopping_a_child_cancels_its_running_call_and_tells_the_parent_what_is_known() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    let call = running(&mut engine, child, "cargo test -p harbor timeout");
    let stopped = engine.step(Event::Interrupt { agent: child });
    assert_eq!(cancelled(&stopped), [call]);
    let told = (stopped.iter()).find_map(|command| match command {
        Command::Consult {
            site: Site::SubagentReturn,
            outcome: Some(outcome),
            ..
        } => Some(outcome.clone()),
        _ => None,
    });
    assert!(told.is_some(), "the parent was not told: {stopped:?}");
    let Some(told) = told else { return };
    assert_eq!(told.status, Status::Error);
    assert!(
        told.text.starts_with(
            "stopped by the operator\nRun(cargo test -p harbor timeout) was stopped. It could not write; only its output is unknown.\nran in the sandbox · requests 1 of 20\n# agent=tester "
        ),
        "{}",
        told.text
    );
    assert!(told.text.contains("uncertain=0"), "{}", told.text);
    // One manifest, and the coverage is the receipt's alone.
    assert_eq!(told.text.matches("# agent=").count(), 1, "{}", told.text);
    assert!(!told.text.contains("# coverage"), "{}", told.text);
    assert!(
        told.trailer()
            .starts_with("# coverage=unknown source=agent:")
    );
    assert_eq!(told.receipt.source, Some("agent:main/tester".to_owned()));
    assert_eq!(told.receipt.coverage, Coverage::Unknown);
}

#[test]
fn a_call_that_returned_before_the_stop_has_its_result_and_no_interrupted_row() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    let first = running(&mut engine, child, "cargo fmt");
    let judged = must(
        asked(&engine.step(Event::ToolReturned {
            call: first,
            outcome: done(),
        })),
        "the result was not recorded",
    );
    engine.step(pass(child, Site::PostTool, judged, Some(first)));
    assert_eq!(engine.phase(child), Some(Phase::Model));
    let stopped = engine.step(Event::Interrupt { agent: child });
    assert!(cancelled(&stopped).is_empty(), "{stopped:?}");
    let text = stopped.iter().find_map(|command| match command {
        Command::Consult {
            outcome: Some(o), ..
        } => Some(o.text.clone()),
        _ => None,
    });
    let text = text.unwrap_or_default();
    assert!(
        text.starts_with(
            "stopped by the operator\nran in the sandbox · requests 2 of 20\n# agent=tester "
        ),
        "{text}"
    );
    assert!(
        text.contains("runs=1") && text.contains("uncertain=0"),
        "{text}"
    );
}

#[test]
fn a_sibling_is_untouched_and_a_late_result_names_its_agent() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    let call = running(&mut engine, child, "sleep 60");
    let stopped = engine.step(Event::Interrupt { agent: child });
    assert_eq!(cancelled(&stopped), [call]);
    // The parent has not been interrupted, only told.
    assert!(!stopped.iter().any(|c| matches!(
        c,
        Command::Show(View::TurnEnded {
            agent: AgentId::MAIN,
            ..
        })
    )));
    let late = engine.step(Event::ToolReturned {
        call,
        outcome: done(),
    });
    assert!(
        late.iter().any(|c| matches!(
            c,
            Command::Show(View::Notice { agent, text })
                if *agent == child && text.contains("late result")
        )),
        "{late:?}"
    );
}

#[test]
fn an_interrupt_while_judging_cancels_nothing() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    must(
        asked(&engine.step(wants(child, "run", Kind::Shell, "ls"))),
        "the command was not judged",
    );
    let stopped = engine.step(Event::Interrupt { agent: child });
    assert!(cancelled(&stopped).is_empty());
}

#[test]
fn a_childs_report_is_its_text_after_its_last_released_result() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    engine.step(Event::ModelText {
        agent: child,
        text: "First I will run the tests.".into(),
    });
    let call = running(&mut engine, child, "cargo test");
    let returned = engine.step(Event::ToolReturned {
        call,
        outcome: done(),
    });
    let judged = must(asked(&returned), "the result was not judged at post-tool");
    engine.step(pass(child, Site::PostTool, judged, Some(call)));
    engine.step(Event::ModelText {
        agent: child,
        text: "All green.".into(),
    });
    let stopped = engine.step(Event::Interrupt { agent: child });
    let text = stopped.iter().find_map(|command| match command {
        Command::Consult {
            outcome: Some(o), ..
        } => Some(o.text.clone()),
        _ => None,
    });
    let text = text.unwrap_or_default();
    assert!(
        text.contains(
            "\nAll green.\nran in the sandbox · requests 2 of 20\n# agent=tester calls=1 "
        ),
        "{text}"
    );
    assert!(text.contains("runs=1"), "{text}");
    assert!(!text.contains("First I will"), "{text}");
}

#[test]
fn a_stopped_call_that_could_write_is_counted_and_what_was_said_is_kept() {
    let (mut engine, _) = Engine::new();
    let child = with_child(&mut engine);
    engine.step(Event::ModelText {
        agent: child,
        text: "The limit is set in src/config.rs.".into(),
    });
    // A result released after the words leaves no words since (#972).
    let first = running(&mut engine, child, "cargo metadata");
    let returned = must(
        asked(&engine.step(Event::ToolReturned {
            call: first,
            outcome: done(),
        })),
        "the result was not recorded",
    );
    engine.step(pass(child, Site::PostTool, returned, Some(first)));
    let judged = must(
        asked(&engine.step(Event::ModelCall {
            agent: child,
            tool: "run".into(),
            kind: Kind::Shell,
            subject: "cargo fmt".into(),
            args: r#"{"write":true}"#.into(),
        })),
        "the command was not judged",
    );
    let Some(Phase::Judging(call, _)) = engine.phase(child) else {
        return;
    };
    engine.step(pass(child, Site::PreTool, judged, Some(call)));
    let stopped = engine.step(Event::Interrupt { agent: child });
    let told = (stopped.iter()).find_map(|command| match command {
        Command::Consult {
            site: Site::SubagentReturn,
            outcome: Some(outcome),
            ..
        } => Some(outcome.text.clone()),
        _ => None,
    });
    let told = told.unwrap_or_default();
    assert!(told.contains("Effects unknown"), "{told}");
    assert!(
        told.contains("The limit is set in src/config.rs."),
        "{told}"
    );
    assert!(told.contains("uncertain=1"), "{told}");
}
