//! Additional `#552` tests: host-assigned address on box head, replay order,
//! session approval coverage without entering grants, grandchild box withdrawal
//! (`NoOrphanBox`), typed operator answer, and `ask_needs_ask`.
use super::super::batch::{started, waits, want};
use super::super::fleet::{settle, spawn_wanted};
use super::{asked_shell, call, question, raised, spawn, texts};
use crate::engine::Engine;
use crate::event::{Command, Event, Released, View, Wanted};
use crate::id::AgentId;
use crate::question::Question;
use crate::site::Verdict;
use crate::tool::Kind;
use writfold_core::native::authority::Act;

fn record_step(engine: &mut Engine, events: &mut Vec<Event>, event: Event) -> Vec<Command> {
    events.push(event.clone());
    engine.step(event)
}

fn record_pass_waits(
    engine: &mut Engine,
    events: &mut Vec<Event>,
    mut cmds: Vec<Command>,
) -> (Vec<Command>, Vec<AgentId>) {
    let mut kids = Vec::new();
    let mut all = Vec::new();
    loop {
        for cmd in &cmds {
            if let Command::Show(View::AgentAdded { agent, .. }) = cmd
                && !kids.contains(agent)
            {
                kids.push(*agent);
            }
        }
        let pending = waits(&cmds);
        all.extend(cmds);
        if pending.is_empty() {
            return (all, kids);
        }
        let mut next = Vec::new();
        for (agent, site, consult, call) in pending {
            next.extend(record_step(
                engine,
                events,
                Event::Verdict {
                    agent,
                    site,
                    consult,
                    call,
                    verdict: Verdict::pass(),
                },
            ));
        }
        cmds = next;
    }
}

fn request_results(cmds: &[Command], who: AgentId) -> Vec<String> {
    cmds.iter()
        .filter_map(|cmd| match cmd {
            Command::Request { agent, released } if *agent == who => Some(
                released
                    .iter()
                    .filter_map(|r| match r {
                        Released::Result { outcome, .. } => Some(outcome.text.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect()
}

fn finish_child(
    engine: &mut Engine,
    events: &mut Vec<Event>,
    who: AgentId,
    say: &str,
) -> Vec<Command> {
    record_step(
        engine,
        events,
        Event::ModelText {
            agent: who,
            text: say.into(),
        },
    );
    let done = record_step(engine, events, Event::ModelDone { agent: who });
    record_pass_waits(engine, events, done).0
}

#[test]
fn request_carries_host_assigned_address_for_permission_and_question() {
    let mut engine = started();
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(
            "tester",
            r#"{"task":"go","askable":["ask","shell"]}"#,
        )],
    });
    let (_, kids) = settle(&mut engine, first);
    let kid = kids[0];
    let perm = asked_shell(&mut engine, kid);
    assert!(perm.iter().any(|cmd| matches!(
        cmd,
        Command::Ask { agent, address, .. } if *agent == kid && address == "main/tester"
    )));
    assert!(perm.iter().any(|cmd| matches!(
        cmd,
        Command::Show(View::Asked { agent, .. }) if *agent == kid
    )));

    let mut engine = started();
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("tester", r#"{"task":"go","askable":["ask"]}"#)],
    });
    let (_, kids) = settle(&mut engine, first);
    let kid = kids[0];
    let q = call(&mut engine, kid, question());
    assert!(q.iter().any(|cmd| matches!(
        cmd,
        Command::Show(View::Asked { agent, .. }) if *agent == kid
    )));
    assert_eq!(crate::engine::address_of(&engine, kid), Some("main/tester"));
}

#[test]
fn two_children_asking_keep_journal_order_on_replay_and_return_in_call_order() {
    let mut events = Vec::new();
    let (mut engine, _) = Engine::new();
    let c0 = record_step(
        &mut engine,
        &mut events,
        Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
            blocks: Vec::new(),
        },
    );
    record_pass_waits(&mut engine, &mut events, c0);
    let args = r#"{"task":"go","askable":["ask"]}"#;
    let c1 = record_step(
        &mut engine,
        &mut events,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_wanted("one", args), spawn_wanted("two", args)],
        },
    );
    let (_, kids) = record_pass_waits(&mut engine, &mut events, c1);
    assert_eq!(kids.len(), 2);

    for who in [kids[1], kids[0]] {
        let q = record_step(
            &mut engine,
            &mut events,
            Event::ModelCalls {
                agent: who,
                calls: vec![question()],
            },
        );
        record_pass_waits(&mut engine, &mut events, q);
    }
    let live_order: Vec<AgentId> = engine.asks.iter().map(|open| open.agent).collect();
    assert_eq!(live_order, [kids[1], kids[0]]);
    assert!(
        !engine.agents[&AgentId::MAIN]
            .released
            .iter()
            .any(|item| matches!(item, Released::Result { .. }))
    );

    for _ in 0..2 {
        let (replayed, _) = crate::replay::replay(events.clone());
        let replay_order: Vec<AgentId> = replayed.asks.iter().map(|open| open.agent).collect();
        assert_eq!(replay_order, live_order);
    }

    let reqs: Vec<_> = engine.asks.iter().map(|o| o.request).collect();
    for req in reqs {
        let ans = record_step(
            &mut engine,
            &mut events,
            Event::OperatorChose {
                request: req,
                choice: crate::question::Choice::Picks(vec![1]),
            },
        );
        record_pass_waits(&mut engine, &mut events, ans);
    }
    finish_child(&mut engine, &mut events, kids[1], "second-done");
    let final_cmds = finish_child(&mut engine, &mut events, kids[0], "first-done");
    let returned = request_results(&final_cmds, AgentId::MAIN);
    assert_eq!(returned.len(), 2, "{returned:?}");
    assert!(returned[0].contains("first-done"), "{returned:?}");
    assert!(returned[1].contains("second-done"), "{returned:?}");
}

fn net_profile(id: &str, askable: Vec<Act>) -> crate::profile::Profile {
    crate::profile::Profile {
        id: id.into(),
        asks: vec![Act::Read, Act::Run, Act::Reach],
        fuel: None,
        own: false,
        model: None,
        effort: None,
        askable: Some(askable),
        rows: Vec::new().into(),
    }
}

fn run_net_call(engine: &mut Engine, agent: AgentId) -> Vec<Command> {
    let mut w = want("run", Kind::Shell, "curl https://example.com");
    w.args = r#"{"network":true,"why":"fetch"}"#.into();
    let out = engine.step(Event::ModelCalls {
        agent,
        calls: vec![w],
    });
    settle(engine, out).0
}

#[test]
fn session_approval_covers_askable_child_not_plain_child_and_never_enters_grants() {
    let mut standings = crate::standings::Standings::default();
    standings.operator.network = Some(writfold_core::native::approval::Standing::Ask);
    let mut engine = Engine::new().0.with_standings(standings);
    let init = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    settle(&mut engine, init);
    engine.step(Event::Profiles(vec![
        net_profile("netter", vec![Act::Run, Act::Reach]),
        net_profile("plainnet", Vec::new()),
    ]));
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![
            spawn_wanted("netter", r#"{"profile":true,"task":"go"}"#),
            spawn_wanted("plainnet", r#"{"profile":true,"task":"go"}"#),
        ],
    });
    let (_, kids) = settle(&mut engine, first);
    let (tester, plain) = (kids[0], kids[1]);
    let tester_lacks = engine.agents[&tester].lacks.clone();
    let plain_lacks = engine.agents[&plain].lacks.clone();

    let perm = run_net_call(&mut engine, tester);
    let req = perm
        .iter()
        .find_map(|cmd| match cmd {
            Command::Ask { request, .. } => Some(*request),
            _ => None,
        })
        .unwrap_or(crate::id::RequestId(0));
    assert_ne!(req.0, 0, "expected network ask box: {perm:?}");
    let approved = engine.step(super::super::ask::answer(
        &engine,
        req.0,
        crate::event::Answer::Session,
    ));
    let call_id = approved.iter().find_map(|cmd| match cmd {
        Command::Dispatch { permit } => Some(permit.call().id),
        _ => None,
    });
    assert!(call_id.is_some(), "{approved:?}");
    if let Some(id) = call_id {
        let done = engine.step(Event::ToolReturned {
            call: id,
            outcome: crate::engine::agents::report(crate::tool::Status::Ok, "ok".into()),
        });
        settle(&mut engine, done);
    }

    assert_eq!(engine.agents[&tester].lacks, tester_lacks);
    assert_eq!(engine.agents[&plain].lacks, plain_lacks);

    let again = run_net_call(&mut engine, tester);
    assert!(raised(&again).is_empty(), "should not re-ask: {again:?}");
    assert!(
        again
            .iter()
            .any(|cmd| matches!(cmd, Command::Dispatch { .. })),
        "session approval should cover askable child: {again:?}"
    );

    let denied = run_net_call(&mut engine, plain);
    assert!(raised(&denied).is_empty(), "{denied:?}");
    assert!(
        !denied
            .iter()
            .any(|cmd| matches!(cmd, Command::Dispatch { .. })),
        "session approval must not cover child without askable: {denied:?}"
    );
}

#[test]
fn stopping_parent_withdraws_child_and_grandchild_boxes_leaving_sibling_open() {
    let mut engine = started();
    let args = r#"{"task":"go","askable":["ask"]}"#;
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("branch", args), spawn_wanted("sibling", args)],
    });
    let (_, kids) = settle(&mut engine, first);
    let (branch, sibling) = (kids[0], kids[1]);

    let (_, grand) = spawn(&mut engine, branch, args);
    call(&mut engine, grand, question());
    call(&mut engine, sibling, question());
    assert_eq!(engine.asks.len(), 2);

    engine.step(Event::Interrupt { agent: branch });
    let remaining: Vec<AgentId> = engine.asks.iter().map(|o| o.agent).collect();
    assert_eq!(remaining, [sibling]);

    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(engine.asks.is_empty());
    assert!(engine.waiting().is_empty());
}

#[test]
fn typed_answer_to_child_appears_as_operators_words_in_child_result() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask"]}"#,
    );
    let q = Question {
        text: "Which config?".into(),
        options: vec![
            ("dev".into(), "local".into()),
            ("prod".into(), "live".into()),
        ],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    let ask_call = Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: "ask".into(),
        kind: Kind::Ask,
        subject: q.text.clone(),
        args: q.encode(),
    };
    call(&mut engine, kid, ask_call);
    assert_eq!(engine.asks.len(), 1);
    let req = engine.asks[0].request;
    let first = engine.step(Event::OperatorChose {
        request: req,
        choice: crate::question::Choice::Typed("use staging".into()),
    });
    let (done, _) = settle(&mut engine, first);
    let said = texts(&done);
    assert!(
        said.iter()
            .any(|t| t.contains("answered by the operator, who wrote: use staging")),
        "{said:?}"
    );
}

#[test]
fn agent_without_ask_grant_is_denied_ask_even_if_askable_names_ask() {
    let mut engine = started();
    let no_ask = crate::profile::Profile {
        id: "noask".into(),
        asks: vec![Act::Read],
        fuel: None,
        own: false,
        model: None,
        effort: None,
        askable: Some(vec![Act::Ask]),
        rows: Vec::new().into(),
    };
    engine.step(Event::Profiles(vec![no_ask]));
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(
            "noask",
            r#"{"profile":true,"task":"go","askable":["ask"]}"#,
        )],
    });
    let (_, kids) = settle(&mut engine, first);
    let kid = kids[0];
    let out = call(&mut engine, kid, question());
    assert!(raised(&out).is_empty(), "{out:?}");
    assert!(engine.asks.is_empty());
}
