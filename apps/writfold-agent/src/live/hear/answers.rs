//! Named operator input while another request is out (#1869).
use super::*;
use std::{
    cell::Cell,
    sync::{Arc, Mutex, mpsc},
};
use writfold_harness::{
    event::{Answer, Closure, Mode, Released},
    mock::{Canned, MockPolicy, MockTools, ScriptedModel},
    port::{Flight, Landed, Model, ModelStep, Tools},
    question::{Choice, Question},
    tool::{Kind, Tool},
    turn::Phase,
};

fn replies() -> [Event; 2] {
    let request = RequestId(1);
    [
        Event::OperatorAnswer {
            request,
            answer: Answer::Once,
            words: 0,
            said: None,
            folders: false,
            digest: "sha256:ab".into(),
        },
        Event::OperatorChose {
            request,
            choice: Choice::Picks(vec![1]),
        },
    ]
}

#[test]
fn named_replies_pass_deferred_input_between_steps_and_beside_work() {
    for reply in replies() {
        let (mut driver, cancel) = (Driver::default(), Cancels::default());
        let mut waiting = Waiting::default();
        hear(
            Msg::Load("notes".into()),
            &mut driver,
            &cancel,
            &mut waiting,
            Clock::from(0),
        );
        hear(
            Msg::Event(reply.clone()),
            &mut driver,
            &cancel,
            &mut waiting,
            Clock::from(0),
        );
        assert!(driver.has_events());
        let heard = beside(Msg::Event(reply.clone()), &mut waiting, &mut Vec::new());
        assert_eq!(heard, Some(reply));
        assert_eq!(waiting.later.len(), 1);
        assert!(matches!(waiting.later.front(), Some(Msg::Load(_))));
    }
}

#[test]
fn a_reply_does_not_pass_a_stop_kept_until_the_call_ends() {
    for (agent, owner) in [
        (AgentId::MAIN, None),
        (AgentId(1), Some(AgentId(1))),
        (AgentId(1), Some(AgentId(2))),
    ] {
        let mut waiting = Waiting::default();
        let mut after = Vec::new();

        waiting.routes.saw(&[View::AgentAdded {
            agent: AgentId(2),
            parent: Some(agent),
            name: "below".into(),
        }]);
        if let Some(owner) = owner {
            waiting.routes.open.insert(RequestId(1), owner);
        }
        let stop = Msg::Event(Event::Interrupt { agent });
        assert_eq!(heard(stop, &mut waiting, &mut after), Heard::Yield);
        for reply in replies() {
            let msg = Msg::Event(reply);
            assert_eq!(heard(msg, &mut waiting, &mut after), Heard::Yield);
        }
        assert!(waiting.later.is_empty());
        assert!(matches!(
            after.first(),
            Some(Msg::Event(Event::Interrupt { .. }))
        ));
        assert_eq!(after.len(), 3);
    }
}

/// The child's job is held until after the box has closed. No thread or
/// wall-clock timeout decides whether the answer won.
#[derive(Default)]
struct HeldChild {
    job: Option<Box<dyn FnOnce() + Send>>,
}

impl Model for HeldChild {
    fn next(&mut self, _: AgentId, _: &[Released]) -> Vec<ModelStep> {
        let question = Question {
            text: "Which one?".into(),
            options: vec![("a".into(), "one".into()), ("b".into(), "two".into())],
            many: false,
            typed: true,
            grant: false,
            claim: false,
        };
        vec![
            ModelStep::Call {
                tool: "spawn".into(),
                kind: Kind::Spawn,
                subject: "one".into(),
                args: "a task".into(),
            },
            ModelStep::Call {
                tool: "ask".into(),
                kind: Kind::Ask,
                subject: question.text.clone(),
                args: question.encode(),
            },
        ]
    }

    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        if agent == AgentId::MAIN {
            return Flight::Here(self.next(agent, released));
        }
        Flight::Away(Box::new(|| Landed::Steps(vec![ModelStep::Done])))
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        self.job = Some(job);
    }
}

#[test]
fn a_timely_choice_closes_the_box_before_the_child_answers() {
    let mut model = HeldChild::default();
    let (engine, _) = Engine::new();
    let mut engine = engine.with_ask_wait(Some(50));
    let mut ports = Ports {
        model: &mut model,
        policy: &mut MockPolicy::default(),
        tools: &MockTools {
            tools: vec![canned("ask", Kind::Ask)],
        },
        journal: None,
    };
    let mut driver = prompted();
    let now = Cell::new(0);
    let mut waiting = Waiting::default();
    let mut reply = None;
    let mut closed = None;
    for _ in 0..100 {
        let mut next = |due: Option<u64>| {
            if let Some(reply) = reply.take() {
                now.set(1);
                return heard(reply, &mut waiting, &mut Vec::new());
            }
            now.set(due.unwrap_or(50));
            Heard::Due
        };
        let mut aside = Aside {
            heard: &mut next,
            show: &mut |_| {},
            wake: Arc::new(|| {}),
            now: &mut || now.get(),
        };
        let Some(views) = driver.pump_beside(&mut engine, &mut ports, Some(&mut aside)) else {
            break;
        };
        for view in views {
            match view {
                View::Asked { request, .. } => {
                    waiting.later.push_back(Msg::Load("notes".into()));
                    reply = Some(Msg::Event(Event::OperatorChose {
                        request,
                        choice: Choice::Picks(vec![1]),
                    }));
                }
                View::Closed { how, .. } => closed = Some(how),
                _ => {}
            }
        }
        if closed.is_some() {
            break;
        }
    }
    assert!(model.job.is_some(), "the child's request was not out");
    assert_eq!(closed, Some(Closure::Answered));
}

fn canned(name: &'static str, kind: Kind) -> Canned {
    Canned {
        name,
        kind,
        replies: Vec::new(),
    }
}

fn prompted() -> Driver {
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    driver
}

fn call(tool: &str, kind: Kind) -> Vec<ModelStep> {
    vec![ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: "a.rs".into(),
        args: "{}".into(),
    }]
}

/// The unused part of a previously sampled idle beat must not extend a
/// permission. Start the sampled clock already past the deadline.
#[test]
fn a_late_permission_expires_before_the_top_drain_or_idle_reply() -> std::io::Result<()> {
    let file = crate::journal::FileJournal::full()?;
    let goal = crate::live::goal::Held::new(Default::default(), file.log());
    for drain in [true, false] {
        let (engine, _) = Engine::new();
        let mut engine = engine.with_ask_wait(Some(50));
        let mut driver = prompted();
        driver.ahead(Event::Mode(Mode::Confirm));
        let mut model = ScriptedModel::default();
        model.script(AgentId::MAIN, vec![call("edit", Kind::Write)]);
        let mut ports = Ports {
            model: &mut model,
            policy: &mut MockPolicy::default(),
            tools: &MockTools {
                tools: vec![canned("edit", Kind::Write)],
            },
            journal: None,
        };
        let views = driver.settle(&mut engine, &mut ports, 50);
        let Some((request, digest)) = views.iter().find_map(|view| match view {
            View::Asked {
                request, detail, ..
            } => Some((*request, detail.digest.clone())),
            _ => None,
        }) else {
            return Err(std::io::Error::other(format!("no permission: {views:?}")));
        };
        assert_eq!(engine.expires_at(), Some(50));
        driver.beat(49, &engine);
        let reply = Event::OperatorAnswer {
            request,
            answer: Answer::Once,
            words: 0,
            said: None,
            folders: false,
            digest,
        };
        let clock = Clock::from(51);
        if drain {
            let (to, from) = mpsc::channel();
            let (seen, _shown) = crate::wake::channel(&Default::default());
            assert!(to.send(Msg::Wake).is_ok());
            assert!(to.send(Msg::Event(reply)).is_ok());
            Ear {
                from: &from,
                seen: &seen,
                goal: &goal,
                cancel: &Cancels::default(),
                waiting: &mut Waiting::default(),
                pulse: &(clock, Arc::new(|| {})),
            }
            .drain(&mut driver);
        } else {
            push(reply, &mut driver, clock);
        }
        let views = driver.settle(&mut engine, &mut ports, 50);
        assert!(
            views.iter().any(|v| matches!(
                v,
                View::Closed {
                    how: Closure::Expired,
                    ..
                }
            )),
            "{views:?}"
        );
        assert!(!views.iter().any(|v| matches!(v, View::CallStarted { .. })));
    }
    Ok(())
}

/// The command cannot finish until the test has advanced the operator clock.
struct HeldRead(MockTools, Mutex<Receiver<()>>);

impl Tools for HeldRead {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        self.0.find(name)
    }

    fn ready(&self, _: &mut dyn FnMut(&str)) {
        if let Ok(go) = self.1.lock() {
            go.recv_timeout(Duration::from_secs(10)).ok();
        }
    }
}

fn children() -> ScriptedModel {
    let mut model = ScriptedModel::default();
    let mut main = HeldChild::default().next(AgentId::MAIN, &[]);
    main.insert(
        0,
        ModelStep::Call {
            tool: "spawn".into(),
            kind: Kind::Spawn,
            subject: "two".into(),
            args: r#"{"task":"go","askable":["ask"]}"#.into(),
        },
    );
    let question = main.last().cloned().into_iter().collect();
    model.script(AgentId::MAIN, vec![main]);
    model.script(AgentId(1), vec![question]);
    model.script(AgentId(2), vec![call("read", Kind::Read)]);
    model
}

#[test]
fn a_child_stop_does_not_expire_the_parent_choice_beside_a_sibling_command() {
    let (engine, _) = Engine::new();
    let mut engine = engine.with_ask_wait(Some(50));
    let mut driver = prompted();
    let (go, receive) = mpsc::channel();
    let tools = MockTools {
        tools: vec![canned("ask", Kind::Ask), canned("read", Kind::Read)],
    };
    let mut ports = Ports {
        model: &mut children(),
        policy: &mut MockPolicy::default(),
        tools: &HeldRead(tools, Mutex::new(receive)),
        journal: None,
    };
    let mut waiting = Waiting::default();
    for _ in 0..100 {
        let Some(views) = driver.pump(&mut engine, &mut ports) else {
            break;
        };
        waiting.routes.saw(&views);
        if matches!(engine.phase(AgentId(2)), Some(Phase::Running(_))) {
            break;
        }
    }
    assert!(matches!(engine.phase(AgentId(2)), Some(Phase::Running(_))));
    assert_eq!(waiting.routes.open.get(&RequestId(1)), Some(&AgentId::MAIN));
    assert_eq!(waiting.routes.open.get(&RequestId(2)), Some(&AgentId(1)));
    let choose = |n| {
        Msg::Event(Event::OperatorChose {
            request: RequestId(n),
            choice: Choice::Picks(vec![1]),
        })
    };
    let stop = Msg::Event(Event::Interrupt { agent: AgentId(1) });
    let mut input = [stop, choose(2), choose(1)].into_iter();
    let mut after = Vec::new();
    let now = Cell::new(1);
    let mut closed = Vec::new();
    let (wake, rung) = mpsc::channel();
    let mut next = |_| {
        if let Some(msg) = input.next() {
            return heard(msg, &mut waiting, &mut after);
        }
        if now.replace(50) < 50 {
            return Heard::Due;
        }
        go.send(()).ok();
        rung.recv_timeout(Duration::from_secs(10)).ok();
        Heard::Woken
    };
    let mut show = |views: Vec<View>| {
        for view in views {
            if let View::Closed { request, how, .. } = view {
                closed.push((request, how));
            }
        }
    };
    let mut aside = Aside {
        heard: &mut next,
        show: &mut show,
        wake: Arc::new(move || {
            wake.send(()).ok();
        }),
        now: &mut || now.get(),
    };
    assert!(
        driver
            .pump_beside(&mut engine, &mut ports, Some(&mut aside))
            .is_some()
    );
    assert_eq!(after.len(), 2);
    assert_eq!(
        closed,
        [
            (RequestId(1), Closure::Answered),
            (RequestId(2), Closure::Expired)
        ]
    );
}
