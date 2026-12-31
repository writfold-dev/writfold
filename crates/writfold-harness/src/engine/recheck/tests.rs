//! Tests for verdict read-stamp re-check before performer start (#1741),
//! covering all five proved `writfold_core::native::verdict` kernels:
//! `cell_unchanged`, `all_unchanged`, `recheck`, `check_stamps`, `approval_holds`.
use super::*;
use crate::drive::{Driver, Ports};
use crate::event::{Answer, Command, Event, Mode, Wanted};
use crate::mock::{Canned, MockTools, Reply, ScriptedModel};
use crate::port::{Asked, ModelStep, Policy};
use crate::site::{CellStamp, Site, Verdict};
use crate::tool::{Coverage, Kind, Status};
use crate::wants::{Act, Wants};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

fn edit_call() -> Wanted {
    Wanted {
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "src/lib.rs".into(),
        args: r#"{"before":"a","after":"b"}"#.into(),
        net: false,
        shows: Vec::new(),
        commit: None,
        wants: Some(Ok(Box::new(Wants::one(Act::Write)))),
        unread: false,
    }
}

fn setup_judged_call(engine: &mut Engine, mode: Mode) -> Call {
    for cmd in engine.step(Event::SessionStart) {
        if let Command::Consult {
            agent,
            site,
            consult,
            call,
            ..
        } = cmd
        {
            engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call: call.map(|c| c.id),
                verdict: Verdict::pass(),
            });
        }
    }
    engine.step(Event::Mode(mode));
    let mut prompt_cmds = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "edit".into(),
        blocks: Vec::new(),
    });
    while !prompt_cmds.is_empty() {
        let mut next = Vec::new();
        for cmd in prompt_cmds {
            if let Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } = cmd
            {
                next.extend(engine.step(Event::Verdict {
                    agent,
                    site,
                    consult,
                    call: call.map(|c| c.id),
                    verdict: Verdict::pass(),
                }));
            }
        }
        prompt_cmds = next;
    }
    let call_cmds = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![edit_call()],
    });
    let call = engine.agents[&AgentId::MAIN].calls[0].call.clone();
    for cmd in call_cmds {
        if let Command::Consult {
            agent,
            site,
            consult,
            call: cid,
            ..
        } = cmd
        {
            engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call: cid.map(|c| c.id),
                verdict: Verdict::pass(),
            });
        }
    }
    call
}

#[test]
fn unchanged_stamps_start_immediately() {
    let (mut engine, _) = Engine::new();
    let call = setup_judged_call(&mut engine, Mode::Auto);
    attach_policy_stamps(
        &mut engine,
        AgentId::MAIN,
        call.id,
        vec![CellStamp {
            target: "rule:0".into(),
            at_judgement: 42,
        }],
    );
    let res = evaluate(&engine, &call, &[42]);
    assert_eq!(res.action, VerdictAction::Start);
    assert!(!res.policy_moved);
    assert!(!res.engine_moved);
    assert!(!res.approval_voided);
}

#[test]
fn policy_stamp_change_triggers_rejudge_and_blocks_stale_pass() {
    let (mut engine, _) = Engine::new();
    let call = setup_judged_call(&mut engine, Mode::Auto);
    attach_policy_stamps(
        &mut engine,
        AgentId::MAIN,
        call.id,
        vec![CellStamp {
            target: "rule:0".into(),
            at_judgement: 42,
        }],
    );
    let res = evaluate(&engine, &call, &[99]);
    assert_eq!(res.action, VerdictAction::Rejudge);
    assert!(res.policy_moved);
}

#[test]
fn engine_mode_change_triggers_check_stamps_rejudge() {
    let (mut engine, _) = Engine::new();
    let call = setup_judged_call(&mut engine, Mode::Auto);
    // Switch mode from Auto to Confirm between pass and performer start.
    engine.step(Event::Mode(Mode::Confirm));
    let res = evaluate(&engine, &call, &[]);
    assert_eq!(res.action, VerdictAction::Rejudge);
    assert!(res.engine_moved);
}

#[test]
fn shown_cell_change_voids_approval_via_cell_unchanged() {
    let (mut engine, _) = Engine::new();
    let call = setup_judged_call(&mut engine, Mode::Confirm);
    if let Some(open) = engine.asks.first() {
        let request = open.request;
        engine.step(Event::OperatorAnswer {
            request,
            answer: Answer::Once,
            words: 0,
            folders: false,
            said: None,
            digest: engine.digest.of(&call),
        });
    }
    assert!(engine.record(&call).is_some_and(|h| h.answered));
    let mut moved_call = call.clone();
    moved_call.args = r#"{"before":"a","after":"CHANGED"}"#.into();
    let res = evaluate(&engine, &moved_call, &[]);
    assert_eq!(res.action, VerdictAction::Rejudge);
    assert!(res.approval_voided);
}

#[test]
fn revoked_approval_voids_approval_holds() {
    let (mut engine, _) = Engine::new();
    let call = setup_judged_call(&mut engine, Mode::Confirm);
    if let Some(open) = engine.asks.first() {
        let request = open.request;
        engine.step(Event::OperatorAnswer {
            request,
            answer: Answer::Once,
            words: 0,
            folders: false,
            said: None,
            digest: engine.digest.of(&call),
        });
    }
    mark_revoked(&mut engine);
    let res = evaluate(&engine, &call, &[]);
    assert_eq!(res.action, VerdictAction::Rejudge);
    assert!(res.approval_voided);
}

struct MovingPolicy {
    stamp: Arc<AtomicU64>,
    deny_now: Arc<AtomicBool>,
    pre_consults: Arc<AtomicU64>,
}

impl Policy for MovingPolicy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        if asked.site == Site::PreTool {
            let n = self.pre_consults.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                // Simulate a rule file changing right after the initial pass.
                self.stamp.store(200, Ordering::SeqCst);
                self.deny_now.store(true, Ordering::SeqCst);
                return Verdict::pass();
            }
            if self.deny_now.load(Ordering::SeqCst) {
                return Verdict::deny("rule changed before start", "re-check policy");
            }
        }
        Verdict::pass()
    }

    fn read_stamps(&mut self, _agent: AgentId, _call: &Call) -> Vec<CellStamp> {
        vec![CellStamp {
            target: "policy:rules".into(),
            at_judgement: 100,
        }]
    }

    fn resample(&mut self, _stamps: &[CellStamp]) -> Vec<u64> {
        vec![self.stamp.load(Ordering::SeqCst)]
    }
}

#[test]
fn driver_rejudges_and_refuses_when_policy_flips_between_pass_and_start() {
    let stamp = Arc::new(AtomicU64::new(100));
    let deny_now = Arc::new(AtomicBool::new(false));
    let pre_consults = Arc::new(AtomicU64::new(0));
    let mut policy = MovingPolicy {
        stamp,
        deny_now,
        pre_consults: Arc::clone(&pre_consults),
    };
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![
                ModelStep::Call {
                    tool: "edit".into(),
                    kind: Kind::Write,
                    subject: "src/lib.rs".into(),
                    args: r#"{"before":"a","after":"b"}"#.into(),
                },
                ModelStep::Done,
            ],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    );
    let mut tools = MockTools::default();
    tools.tools.push(Canned {
        name: "edit",
        kind: Kind::Write,
        replies: vec![Reply {
            subject: "",
            progress: &[],
            text: "should never run",
            source: "mock",
            coverage: Coverage::Whole,
        }],
    });
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Mode(Mode::Auto));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "edit".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let views = driver.settle(&mut engine, &mut ports, 64);
    assert!(
        pre_consults.load(Ordering::SeqCst) >= 2,
        "policy must be re-consulted when read stamp moved"
    );
    let ran_ok = views.iter().any(|v| {
        matches!(
            v,
            crate::event::View::CallFinished {
                status: Status::Ok,
                ..
            }
        )
    });
    assert!(
        !ran_ok,
        "performer must never run on a stale pass after policy flipped to deny"
    );
}
