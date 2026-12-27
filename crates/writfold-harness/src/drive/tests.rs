use super::*;
use crate::event::{Attach, Named};
use crate::port::ModelStep;
use crate::tool::{Coverage, Receipt, Status};
use crate::{
    id::AgentId,
    mock::{MockPolicy, ScriptedModel, demo},
    tool::Kind,
    wants::{Act, Places, Wants},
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

/// What a prompt brings is only named by the host: the driver asks each
/// call's tool for its effects, so the file is read and reaches the model.
#[test]
fn a_call_a_prompt_brings_has_its_tools_effects() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(AgentId::MAIN, vec![Vec::new()]);
    let (mut policy, tools) = (MockPolicy::default(), demo::tools());
    let mut driver = Driver::default();
    let text = "see @src/config.rs".to_owned();
    driver.push(Event::Attach(Box::new(Attach {
        text: text.clone(),
        named: vec![Named {
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: "src/config.rs".to_owned(),
            args: String::new(),
        }],
        reads: Vec::new(),
        unlooked: Vec::new(),
        places: Vec::new(),
    })));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text,
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let shown = driver.settle(&mut engine, &mut ports, 1_000);
    let read =
        |view: &View| matches!(view, View::CallFinished { status, .. } if *status == Status::Ok);
    assert!(shown.iter().any(read), "{shown:?}");
    assert_eq!(failed(&shown), 0, "{shown:?}");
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

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::default())
    }

    fn run(
        &self,
        _call: &Call,
        _: &crate::claim::Claims<'_>,
        _progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        Outcome {
            did: Vec::new(),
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

/// A tool that counts how often it is asked what a call does.
#[derive(Default)]
struct Counting(std::sync::atomic::AtomicUsize);

impl crate::tool::Tool for Counting {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Wants::one(Act::Read))
    }

    fn run(
        &self,
        call: &Call,
        claims: &crate::claim::Claims<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        Forger.run(call, claims, progress)
    }
}

impl Tools for Counting {
    fn find(&self, _name: &str) -> Option<&dyn crate::tool::Tool> {
        Some(self)
    }
}

/// #1350: effects are said once for each call, when it arrives.
#[test]
fn a_tool_is_asked_once_what_each_call_does() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let call = |subject: &str| ModelStep::Call {
        tool: "read".to_owned(),
        kind: Kind::Read,
        subject: subject.to_owned(),
        args: String::new(),
    };
    model.script(AgentId::MAIN, vec![vec![call("a"), call("b")]]);
    let mut policy = MockPolicy::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
    });
    let tools = Counting::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    driver.settle(&mut engine, &mut ports, 1_000);
    assert_eq!(tools.0.load(std::sync::atomic::Ordering::SeqCst), 2);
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

/// An idle session's beats are not events, and the next event has the last
/// one before it: the engine ends as the one that was given every beat. A
/// beat that ends something is given at once (#876).
#[test]
fn idle_beats_are_given_only_when_they_count() {
    let prompt = || Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
    };
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    for now in [250, 500, 750] {
        driver.beat(now, &engine);
        assert!(driver.idle(), "nothing to apply or to journal");
    }
    driver.push(prompt());
    let events: Vec<Event> = driver.queue.drain(..).collect();
    assert_eq!(events, [Event::Tick { now_ms: 750 }, prompt()]);
    let (mut every, _) = Engine::new();
    for now_ms in [250, 500, 750] {
        every.step(Event::Tick { now_ms });
    }
    every.step(prompt());
    for event in events {
        engine.step(event);
    }
    assert_eq!(engine.now_ms(), every.now_ms());
    assert_eq!(engine.expires_at(), every.expires_at());
    // The prompt's site has a deadline now, which a beat must bring.
    let at = engine.expires_at().unwrap_or(0);
    assert!(at > 750);
    driver.beat(at.saturating_sub(1), &engine);
    assert!(driver.queue.is_empty());
    driver.beat(at, &engine);
    assert_eq!(driver.queue.pop_front(), Some(Event::Tick { now_ms: at }));
    assert!(
        !engine.step(Event::Tick { now_ms: at }).is_empty(),
        "it expired"
    );
}

/// A call whose arguments did not read is refused alone (#1836): the call
/// beside it runs, nothing of the unread one does, and the turn goes on.
#[test]
fn a_call_that_did_not_read_is_refused_alone() {
    let kinds = [
        ("read", Kind::Read),
        ("run", Kind::Shell),
        ("commit", Kind::Commit),
        ("worktree", Kind::Worktree),
        ("kb", Kind::Kb),
        ("spawn", Kind::Spawn),
        ("mail", Kind::Mail),
        ("ask", Kind::Ask),
        ("edit", Kind::Write),
    ];
    for (tool, kind) in kinds {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        let unread = ModelStep::Unread {
            tool: tool.to_owned(),
            kind,
            args: "{\"x\":1}".to_owned(),
            why: format!("{tool}: unknown argument \"x\"; next: {tool} takes path"),
        };
        let good = ModelStep::Call {
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: "src/config.rs".to_owned(),
            args: String::new(),
        };
        model.script(
            AgentId::MAIN,
            vec![vec![unread, good], vec![ModelStep::Done]],
        );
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
        let shown = driver.settle(&mut engine, &mut ports, 1_000);
        let said = "unknown argument \"x\"";
        let refused = shown.iter().any(|view| {
            matches!(view, View::Refused { reason, fix: Some(fix), .. }
                if reason.contains(said) && fix.contains("takes path"))
        });
        assert!(refused, "{tool}: {shown:?}");
        let ran = shown
            .iter()
            .any(|view| matches!(view, View::CallFinished { status, .. } if *status == Status::Ok));
        assert!(ran, "{tool}: {shown:?}");
        assert!(
            !shown
                .iter()
                .any(|view| matches!(view, View::AgentAdded { .. })),
            "{tool}"
        );
        assert_eq!(
            engine.phase(AgentId::MAIN),
            Some(crate::turn::Phase::Idle),
            "{tool}: {shown:?}"
        );
    }
}
