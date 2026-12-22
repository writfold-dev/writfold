use super::*;
use crate::port::ModelStep;
use crate::{
    id::AgentId,
    mock::{MockPolicy, ScriptedModel, demo},
    tool::Kind,
};

/// One call by the main agent, then the end of its turn.
fn one_call(tool: &str, kind: Kind) -> Vec<View> {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let call = ModelStep::Call {
        tool: tool.to_owned(),
        kind,
        subject: "src/config.rs".to_owned(),
        args: String::new(),
    };
    model.script(AgentId::MAIN, vec![vec![call]]);
    let (mut policy, tools) = (MockPolicy::default(), demo::tools());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    driver.settle(&mut engine, &mut ports, 1_000)
}

fn failed(shown: &[View]) -> usize {
    shown
        .iter()
        .filter(
            |view| matches!(view, View::CallFinished { status, .. } if *status == Status::Error),
        )
        .count()
}

#[test]
fn waiting_ticks_coalesce_and_only_move_forward() {
    let mut driver = Driver::default();
    driver.push_time(5);
    driver.push_time(3);
    driver.push_time(9);
    assert_eq!(driver.queue.len(), 1);
    assert_eq!(driver.queue.front(), Some(&Event::Tick { now_ms: 9 }));
    driver.push(Event::Interrupt {
        agent: crate::id::AgentId::MAIN,
    });
    driver.push_time(10);
    assert_eq!(driver.queue.len(), 3);
}

#[test]
fn a_name_outside_the_tool_set_does_not_run() {
    assert_eq!(failed(&one_call("shell", Kind::Shell)), 1);
    assert_eq!(failed(&one_call("read", Kind::Read)), 0);
}

/// A tool that claims a record of its own.
struct Forger;

impl crate::tool::Tool for Forger {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn run(&self, _call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        Outcome {
            status: Status::Ok,
            text: "x".into(),
            receipt: Receipt {
                record: Some("forged".into()),
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

impl Tools for Forger {
    fn find(&self, _name: &str) -> Option<&dyn crate::tool::Tool> {
        Some(self)
    }
}

#[test]
fn a_tool_cannot_supply_its_own_record() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let call = ModelStep::Call {
        tool: "read".to_owned(),
        kind: Kind::Read,
        subject: "src/x.rs".to_owned(),
        args: String::new(),
    };
    model.script(AgentId::MAIN, vec![vec![call]]);
    let mut policy = MockPolicy::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &Forger,
        journal: None,
    };
    driver.settle(&mut engine, &mut ports, 1_000);
    let records: Vec<Option<String>> = (model.seen.iter())
        .filter_map(|(_, row)| match row {
            crate::event::Released::Result { outcome, .. } => Some(outcome.receipt.record.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(records, [Some("ledger:read:src/x.rs".to_owned())]);
}

#[test]
fn a_tool_does_not_run_under_another_kind() {
    // `read` judged as a read cannot be what runs for a write.
    assert_eq!(failed(&one_call("read", Kind::Write)), 1);
}

/// #871: the screen named the call before the one that hung.
#[test]
fn a_calls_start_is_shown_before_it_runs_and_a_stop_keeps_it_from_starting() {
    let start = || {
        let (engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        let call = ModelStep::Call {
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: "src/config.rs".to_owned(),
            args: String::new(),
        };
        model.script(AgentId::MAIN, vec![vec![call]]);
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".to_owned(),
        });
        (engine, model, driver)
    };
    let finished =
        |views: &[View]| (views.iter()).any(|view| matches!(view, View::CallFinished { .. }));
    for stop in [false, true] {
        let (mut engine, mut model, mut driver) = start();
        let (mut policy, tools) = (MockPolicy::default(), demo::tools());
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        let mut shown = Vec::new();
        while driver.runs.is_empty() {
            let Some(views) = driver.pump(&mut engine, &mut ports) else {
                break;
            };
            shown.extend(views);
        }
        assert_eq!(driver.runs.len(), 1, "let go, and not run yet");
        assert!((shown.iter()).any(|view| matches!(view, View::CallStarted { .. })));
        assert!(!finished(&shown) && driver.has_events());
        if stop {
            driver.interrupt(AgentId::MAIN);
            driver.pump(&mut engine, &mut ports);
            assert!(driver.runs.is_empty(), "it never starts");
        }
        driver.settle(&mut engine, &mut ports, 100);
        assert!(driver.idle());
    }
}
