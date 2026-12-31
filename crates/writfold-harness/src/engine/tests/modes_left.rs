//! A call that has not started is judged again in the mode it starts in.
use super::batch::waits;
use super::modes::{asked, asking, judged, network, opened, permit, ran, removes, wanted};
use crate::engine::{AtStart, Engine, Permit};
use crate::event::Answer;
use crate::event::{Command, Event, Mode, Released, View, Wanted};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::Verdict;
use crate::standings::Standings;
use crate::standings::Words;
use crate::tool::Kind;
use writfold_core::guard::Decision;
/// Answer every site with a pass, those that follow too.
fn passed(engine: &mut Engine, mut all: Vec<Command>) -> Vec<Command> {
    let mut at = 0;
    while at < all.len() {
        for (agent, site, consult, call) in waits(&all[at..=at]) {
            all.extend(engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            }));
        }
        at += 1;
    }
    all
}

/// What a dispatched call makes of its start after the operator left open.
fn left_open(engine: &mut Engine, call: Wanted) -> Option<(CallId, AtStart)> {
    let out = judged(engine, call, Verdict::pass());
    let permit = permit(&out)?;
    let call = permit.call().clone();
    engine.step(Event::Mode(Mode::Confirm));
    Some((call.id, engine.at_start(&call)))
}

/// A call that has not started is judged again in the mode it starts in: it
/// runs as any call there, or asks where it would now need an answer (#1429).
#[test]
fn a_call_not_started_when_open_is_left_is_judged_again() {
    let mut engine = opened(Standings::default());
    let now = left_open(&mut engine, removes());
    let allowed = match now {
        Some((_, AtStart::Start(a))) => Some(a),
        _ => None,
    };
    assert!(
        allowed
            .as_ref()
            .is_some_and(|a| !a.free() && !a.open && a.dropped.is_empty()),
        "{allowed:?}"
    );
    let silent = || Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    let outside = wanted("run", Kind::Shell, "make", r#"{"outside":true}"#);
    let secret = wanted("run", Kind::Shell, "cat key", r#"{"read":["~/.ssh"]}"#);
    for call in [outside, secret, network()] {
        let mut engine = opened(silent());
        let now = left_open(&mut engine, call);
        assert!(matches!(now, Some((_, AtStart::Ask))), "{now:?}");
    }
}

/// The three orders when leaving `open` (#1429):
/// 1. Left before dispatch (while at pre-tool) -> raises box on verdict.
/// 2. Left between dispatch and start -> `at_start` asks, `Event::Starting`
///    raises the box; a yes runs it, a no ends it with the operator's refusal.
/// 3. Left while running -> keeps its permit and finishes normally.
#[test]
fn leaving_open_in_all_three_orders() {
    let silent = || Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    // 1. Left before dispatch: mode leaves open while call is at pre-tool.
    {
        let mut engine = opened(silent());
        let out = engine.step(Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![network()],
        });
        engine.step(Event::Mode(Mode::Auto));
        let mut after = Vec::new();
        for (agent, site, consult, call) in waits(&out) {
            after.extend(engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            }));
        }
        assert!(asked(&after) && !ran(&after), "{after:?}");
    }
    // 2. Left between dispatch and start: yes runs it, no refuses it.
    for approve in [true, false] {
        reask_between_dispatch_and_start(approve);
    }
    // 3. Left while running: call already started keeps its permit.
    {
        let mut engine = opened(silent());
        let out = judged(&mut engine, network(), Verdict::pass());
        let call = permit(&out).map(|p| p.call().clone());
        assert!(call.is_some(), "not dispatched in open: {out:?}");
        if let Some(call) = call {
            let started = engine.at_start(&call);
            assert!(
                matches!(started, AtStart::Start(ref a) if a.free()),
                "expected call to start free in open: {started:?}"
            );
            // Mode changes while the tool is running; its return records normally.
            engine.step(Event::Mode(Mode::Confirm));
            let back = engine.step(Event::ToolReturned {
                call: call.id,
                outcome: super::batch::ok("fetched"),
            });
            assert!(!asked(&back), "running call must not reask: {back:?}");
            let done = passed(&mut engine, back);
            let released = done.iter().any(|cmd| {
                matches!(cmd, Command::Request { released, .. } if released.iter().any(|r| matches!(r, Released::Result { outcome, .. } if outcome.text == "fetched")))
            });
            assert!(
                released,
                "running call keeps its permit and releases: {done:?}"
            );
        }
    }
}

fn reask_between_dispatch_and_start(approve: bool) {
    let silent = Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    let mut engine = opened(silent);
    let out = judged(&mut engine, network(), Verdict::pass());
    let call = permit(&out).map(|p| p.call().clone());
    assert!(call.is_some(), "not dispatched in open: {out:?}");
    let Some(call) = call else {
        return;
    };
    engine.step(Event::Mode(Mode::Auto));
    assert!(matches!(engine.at_start(&call), AtStart::Ask));
    let reasked = engine.step(Event::Starting {
        agent: call.agent,
        call: call.id,
    });
    assert!(asked(&reasked), "box not raised on reask: {reasked:?}");
    let (request, digest) = reasked
        .iter()
        .find_map(|command| match command {
            Command::Show(View::Asked {
                request, detail, ..
            }) => Some((*request, detail.digest.clone())),
            _ => None,
        })
        .unwrap_or((RequestId(0), String::new()));
    assert_ne!(request, RequestId(0));
    let answered = engine.step(Event::OperatorAnswer {
        request,
        answer: if approve {
            Answer::Once
        } else {
            Answer::Refuse
        },
        words: 0,
        said: None,
        folders: false,
        digest,
    });
    if approve {
        assert!(
            permit(&answered).is_some(),
            "yes must dispatch: {answered:?}"
        );
        assert!(matches!(engine.at_start(&call), AtStart::Start(a) if a.answered));
    } else {
        assert!(!ran(&answered), "no must not dispatch: {answered:?}");
        let refused = answered.iter().any(|cmd| match cmd {
            Command::Request { released, .. } => released.iter().any(|row| {
                matches!(row, Released::Refusal { reason, .. } if reason.contains("operator refused"))
            }),
            _ => false,
        });
        assert!(
            refused,
            "no must refuse with operator refusal: {answered:?}"
        );
    }
}

/// Leaving `open` between dispatch and start through the Driver raises the
/// box; answering yes runs the tool and answering no refuses it (#1429).
#[test]
fn driver_raises_box_when_open_is_left_between_dispatch_and_start() {
    for approve in [true, false] {
        driver_reask_case(approve);
    }
}

struct NetRun;

impl crate::tool::Tool for NetRun {
    fn name(&self) -> &'static str {
        "run"
    }
    fn kind(&self) -> Kind {
        Kind::Shell
    }
    fn effects(
        &self,
        _: AgentId,
        _: &crate::tool::Call,
        _: &dyn crate::wants::Places,
    ) -> Result<crate::wants::Wants, String> {
        use crate::wants::{Act, At, Want, Wants};
        Ok(Wants {
            must: vec![
                Want::tree(Act::Run),
                Want::new(Act::Reach, At::Beyond, Vec::new()),
            ],
            would: vec![Want::new(Act::Run, At::Guarded, Vec::new())],
        })
    }
    fn run(
        &self,
        _: &crate::tool::Call,
        _: &crate::claim::Claims<'_>,
        _: &mut dyn FnMut(&str),
    ) -> crate::tool::Outcome {
        super::batch::ok("ran-ok")
    }
}

struct NetTools(NetRun);

impl crate::port::Tools for NetTools {
    fn find(&self, name: &str) -> Option<&dyn crate::tool::Tool> {
        (name == "run").then_some(&self.0 as &dyn crate::tool::Tool)
    }
}

fn driver_reask_case(approve: bool) {
    use crate::drive::{Driver, Ports};
    use crate::mock::{MemoryJournal, MockPolicy, ScriptedModel};
    use crate::port::ModelStep;
    let standings = Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    let (mut engine, _) = Engine::new();
    engine = engine.with_standings(standings);
    engine.step(Event::AllowOpen { keep: false });
    engine.step(Event::Mode(Mode::Open));
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![ModelStep::Call {
                tool: "run".into(),
                kind: Kind::Shell,
                subject: "curl x.dev".into(),
                args: r#"{"network":true,"why":"x"}"#.into(),
            }],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    );
    let mut policy = MockPolicy::default();
    let tools = NetTools(NetRun);
    let mut journal = MemoryJournal::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (mut asked_box, mut left, mut ran_tool) = (None, false, false);
    for _ in 0..80 {
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        let Some(views) = driver.pump(&mut engine, &mut ports) else {
            break;
        };
        for view in &views {
            if !left && matches!(view, View::CallStarted { tool, .. } if tool == "run") {
                left = true;
                driver.push(Event::Mode(Mode::Auto));
            }
            if let View::Asked {
                request, detail, ..
            } = view
            {
                asked_box = Some((*request, detail.digest.clone()));
                driver.push(Event::OperatorAnswer {
                    request: *request,
                    answer: if approve {
                        Answer::Once
                    } else {
                        Answer::Refuse
                    },
                    words: 0,
                    said: None,
                    folders: false,
                    digest: detail.digest.clone(),
                });
            }
            if matches!(view, View::CallFinished { .. }) {
                ran_tool = true;
            }
        }
    }
    assert!(left, "call was dispatched before mode switch");
    assert!(asked_box.is_some(), "box must be raised on mode switch");
    assert_eq!(ran_tool, approve, "approve={approve}");
}

/// A rule asks, the operator leaves open, then says yes: the yes is for
/// what was named, and the free run it never named is not taken with it.
#[test]
fn an_answer_given_after_leaving_open_holds_only_what_it_named() {
    let mut engine = opened(Standings::default());
    let mut ask = Verdict::deny("rule asks", "choose another call");
    ask.decision = Decision::Ask.into();
    ask.fix = None;
    let out = judged(&mut engine, removes(), ask.clone());
    assert!(
        !asked(&out) && ran(&out),
        "in open a rule's ask is held: {out:?}"
    );
    let mut engine = asking();
    let out = judged(&mut engine, removes(), ask);
    assert!(asked(&out), "{out:?}");
    let digest = out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, .. }) => Some(detail.digest.clone()),
        _ => None,
    });
    let out = engine.step(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest: digest.unwrap_or_default(),
    });
    let allowed = permit(&out).map(Permit::allowed);
    assert!(
        allowed.is_some_and(|a| a.answered && !a.free()),
        "{allowed:?}"
    );
}

/// A child's call is judged again as any other.
#[test]
fn a_childs_call_not_started_when_open_is_left_is_judged_again() {
    let mut engine = opened(Standings::default());
    let spawn = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![wanted("spawn", Kind::Spawn, "reviewer", "{}")],
    });
    let spawned = passed(&mut engine, spawn);
    let child = spawned.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    });
    let out = engine.step(Event::ModelCalls {
        agent: child.unwrap_or(AgentId::MAIN),
        calls: vec![removes()],
    });
    let out = passed(&mut engine, out);
    let permit = permit(&out).filter(|p| p.call().agent != AgentId::MAIN);
    assert!(permit.is_some(), "{out:?}");
    engine.step(Event::Mode(Mode::Confirm));
    let now = permit.map(|p| engine.at_start(p.call()));
    assert!(
        matches!(now, Some(AtStart::Start(ref a)) if !a.free() && !a.open),
        "{now:?}"
    );
}
