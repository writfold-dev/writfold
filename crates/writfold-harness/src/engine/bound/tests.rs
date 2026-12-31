//! Acceptance tests for #1747 (a bound shown beforehand for a child and a plan step):
//! 1. A scripted child under an approved bound makes 10 calls with ONLY ONE question (at spawn).
//! 2. A call outside the approved bound is refused, names the bound, and raises ZERO `View::Asked`.
//! 3. A plan step with named tools enforces its approved bound the same way.
use super::*;
use crate::drive::{Driver, Ports};
use crate::event::{Answer, Event, Mode, View};
use crate::id::RequestId;
use crate::mock::{Canned, MockPolicy, MockTools, Reply, ScriptedModel};
use crate::port::ModelStep;
use crate::tool::{Coverage, Kind, Status};

fn mock_tools() -> MockTools {
    let mut tools = MockTools::default();
    let reply = |text: &'static str| {
        vec![Reply {
            subject: "",
            progress: &[],
            text,
            source: "mock",
            coverage: Coverage::Whole,
        }]
    };
    for (name, kind, text) in [
        ("read", Kind::Read, "read ok"),
        ("edit", Kind::Write, "edit ok"),
        ("run", Kind::Shell, "run ok"),
        ("web", Kind::Web, "web ok"),
    ] {
        tools.tools.push(Canned {
            name,
            kind,
            replies: reply(text),
        });
    }
    tools
}

fn step_call(tool: &str, kind: Kind, subject: &str, args: &str) -> Vec<ModelStep> {
    vec![
        ModelStep::Call {
            tool: tool.into(),
            kind,
            subject: subject.into(),
            args: args.into(),
        },
        ModelStep::Done,
    ]
}

fn step_text(text: &str) -> Vec<ModelStep> {
    vec![ModelStep::Text(text.into()), ModelStep::Done]
}

fn start_confirm(prompt: &str) -> (Engine, Driver) {
    let (engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::Mode(Mode::Confirm));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt.into(),
        blocks: Vec::new(),
    });
    (engine, driver)
}

fn first_asked(views: &[View]) -> Result<(RequestId, String, Detail), String> {
    views
        .iter()
        .find_map(|v| match v {
            View::Asked {
                request,
                tool,
                detail,
                ..
            } => Some((*request, tool.clone(), (**detail).clone())),
            _ => None,
        })
        .ok_or_else(|| "expected one View::Asked".into())
}

fn approve_once(driver: &mut Driver, request: RequestId, digest: String) {
    driver.push(Event::OperatorAnswer {
        request,
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest,
    });
}

#[test]
fn scripted_child_under_approved_bound_makes_ten_calls_with_one_question() -> Result<(), String> {
    let mut model = ScriptedModel::default();
    let spawn_args = r#"{"task":"ten changes","write":true,"bound":true,"tools":["read","edit","run"],"requests":15,"max_calls":10}"#;
    model.script(
        AgentId::MAIN,
        vec![
            step_call("spawn", Kind::Spawn, "fixer", spawn_args),
            step_text("child finished"),
        ],
    );
    let mut child_steps: Vec<_> = (0..10)
        .map(|i| match i % 3 {
            0 => step_call(
                "edit",
                Kind::Write,
                &format!("src/f{i}.rs"),
                r#"{"before":"a","after":"b"}"#,
            ),
            1 => step_call("read", Kind::Read, &format!("src/f{i}.rs"), ""),
            _ => step_call("run", Kind::Shell, "cargo test", r#"{"write":true}"#),
        })
        .collect();
    child_steps.push(step_text("all ten done"));
    model.script(AgentId(1), child_steps);

    let (mut engine, mut driver) = start_confirm("run bounded child");
    let (mut policy, tools) = (MockPolicy::default(), mock_tools());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };

    let mut views = driver.settle(&mut engine, &mut ports, 64);
    let (req, tool, detail) = first_asked(&views)?;
    assert_eq!(tool, "spawn");
    let asks = detail.asks.join("\n");
    for expected in [
        "child bound (fixer)",
        "read=work tree",
        "change=shared work tree",
        "run=contained commands",
        "send=nothing",
        "10 calls",
    ] {
        assert!(asks.contains(expected), "missing `{expected}` in {asks}");
    }
    approve_once(&mut driver, req, detail.digest);
    views.extend(driver.settle(&mut engine, &mut ports, 256));

    let asked_count = views
        .iter()
        .filter(|v| matches!(v, View::Asked { .. }))
        .count();
    assert_eq!(asked_count, 1, "expected only one question at spawn");
    let ok_finished = views
        .iter()
        .filter(|v| {
            matches!(
                v,
                View::CallFinished {
                    status: Status::Ok,
                    ..
                }
            )
        })
        .count();
    assert_eq!(ok_finished, 11, "all 10 child calls + spawn must succeed");
    Ok(())
}

#[test]
fn call_outside_approved_bound_is_refused_names_bound_and_asks_nobody() -> Result<(), String> {
    let mut model = ScriptedModel::default();
    let spawn_args =
        r#"{"task":"inspect only","bound":true,"tools":["read"],"requests":5,"max_calls":2}"#;
    model.script(
        AgentId::MAIN,
        vec![
            step_call("spawn", Kind::Spawn, "scout", spawn_args),
            step_text("done"),
        ],
    );
    model.script(
        AgentId(1),
        vec![
            step_call("read", Kind::Read, "src/a.rs", ""),
            step_call(
                "edit",
                Kind::Write,
                "src/a.rs",
                r#"{"before":"a","after":"b"}"#,
            ),
            step_call("web", Kind::Web, "https://example.org", "{}"),
            step_call("read", Kind::Read, "src/b.rs", ""),
            step_call("read", Kind::Read, "src/c.rs", ""),
            step_text("finished"),
        ],
    );

    let (mut engine, mut driver) = start_confirm("spawn bounded scout");
    let (mut policy, tools) = (MockPolicy::default(), mock_tools());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };

    let views = driver.settle(&mut engine, &mut ports, 64);
    let (req, _, detail) = first_asked(&views)?;
    approve_once(&mut driver, req, detail.digest);
    let after = driver.settle(&mut engine, &mut ports, 256);

    assert_eq!(
        after
            .iter()
            .filter(|v| matches!(v, View::Asked { .. }))
            .count(),
        0,
        "calls outside bound must raise ZERO View::Asked"
    );
    let refusals: Vec<String> = after
        .iter()
        .filter_map(|v| match v {
            View::Refused {
                agent: AgentId(1),
                reason,
                ..
            } => Some(reason.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(refusals.len(), 3, "{refusals:?}");
    for r in &refusals {
        assert!(r.contains("child bound (scout)"), "{r}");
    }
    assert!(
        refusals[2].contains("call budget of 2 exhausted"),
        "{}",
        refusals[2]
    );
    Ok(())
}

#[test]
fn plan_step_with_named_tools_enforces_approved_bound_without_mid_run_questions() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            step_call(
                "edit",
                Kind::Write,
                "src/lib.rs",
                r#"{"before":"old","after":"new"}"#,
            ),
            step_call("run", Kind::Shell, "cargo test", "{}"),
            step_call("web", Kind::Web, "https://example.org", "{}"),
            step_text("step done"),
        ],
    );

    let (mut engine, mut driver) = start_confirm("execute implement step");
    let step_bound = for_plan_step(
        "implement",
        &["read".into(), "edit".into()],
        Some(10),
        Some(5),
    );
    let summary = step_bound.summary();
    for expected in [
        "plan step bound (implement)",
        "read=work tree",
        "change=shared work tree",
        "run=nothing",
        "send=nothing",
    ] {
        assert!(
            summary.contains(expected),
            "missing `{expected}` in {summary}"
        );
    }
    approve_plan_step(&mut engine, AgentId::MAIN, step_bound);

    let (mut policy, tools) = (MockPolicy::default(), mock_tools());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };

    let views = driver.settle(&mut engine, &mut ports, 128);
    assert_eq!(
        views
            .iter()
            .filter(|v| matches!(v, View::Asked { .. }))
            .count(),
        0,
        "plan step bound must ask ZERO mid-run questions"
    );
    let ok_count = views
        .iter()
        .filter(|v| {
            matches!(
                v,
                View::CallFinished {
                    status: Status::Ok,
                    ..
                }
            )
        })
        .count();
    assert_eq!(ok_count, 1, "edit inside plan step bound must run");
    let refusals: Vec<String> = views
        .iter()
        .filter_map(|v| match v {
            View::Refused { reason, .. } => Some(reason.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(refusals.len(), 2, "{refusals:?}");
    for r in &refusals {
        assert!(r.contains("plan step bound (implement)"), "{r}");
    }
}
