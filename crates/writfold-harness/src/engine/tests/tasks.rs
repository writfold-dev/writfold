//! The roster of background tasks (#989): each fact applied through
//! `native::task`, and a replay of any prefix of what was applied holds the
//! same roster as the session that ran.
use crate::engine::{Engine, tasks::Held};
use crate::event::{Bounds, Command, Event, TaskFact, TaskOrder, Wanted};
use crate::id::{AgentId, CallId, Consult};
use crate::replay;
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::Phase;
use std::collections::BTreeSet;
use writfold_core::native::task::{Limits, State, takes};

mod rights;

/// A small generator: the sequences are the same on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        let at = self.below(u64::try_from(from.len()).unwrap_or(0));
        from.get(usize::try_from(at).ok()?).cloned()
    }
}

/// What the session is waiting on, as its commands said.
#[derive(Default)]
struct Outside {
    consults: Vec<(AgentId, Site, Consult, Option<CallId>)>,
    running: Vec<CallId>,
    orders: Vec<TaskOrder>,
}

impl Outside {
    fn heard(&mut self, commands: &[Command]) {
        for command in commands {
            match command {
                Command::Consult {
                    agent,
                    site,
                    consult,
                    call,
                    ..
                } => {
                    self.consults
                        .push((*agent, *site, *consult, call.as_ref().map(|call| call.id)))
                }
                Command::Dispatch { permit } => self.running.push(permit.call().id),
                Command::Task(order) => self.orders.push(order.clone()),
                _ => {}
            }
        }
    }
}

/// Settings differ from start to start, as they do between releases.
fn bounds(rng: &mut Rng) -> Bounds {
    let of = |rng: &mut Rng, most: u64| usize::try_from(1 + rng.below(most)).unwrap_or(1);
    Bounds {
        limits: Limits {
            session: of(rng, 4),
            agent: of(rng, 2),
        },
        life_s: if rng.below(3) == 0 { 60 } else { 28_800 },
    }
}

/// A call to leave a command running, asking for one rung or another.
fn run_call(kind: Kind, rng: &mut Rng) -> Wanted {
    let args = rng.pick(&[
        r#"{"background":true}"#,
        r#"{"background":true,"write":true}"#,
        r#"{"background":true,"network":true}"#,
        r#"{"background":true,"outside":true}"#,
    ]);
    Wanted {
        tool: if kind == Kind::Spawn { "spawn" } else { "run" }.into(),
        kind,
        subject: if kind == Kind::Spawn {
            "worker".into()
        } else {
            "npm run dev".into()
        },
        args: args.unwrap_or_default().into(),
        net: false,
        shows: Vec::new(),
    }
}

fn start(call: CallId, rng: &mut Rng) -> Event {
    Event::Task(Box::new(TaskFact::Start {
        call,
        contained: rng.below(8) != 0,
        ignored: vec!["target".into(), "node_modules".into()],
        bounds: bounds(rng),
    }))
}

/// A fact about some task, which need not exist.
fn task_fact(outside: &Outside, rng: &mut Rng) -> Option<TaskFact> {
    let id = 1 + rng.below(8);
    Some(match rng.below(7) {
        0 => TaskFact::Exited {
            id,
            code: i32::try_from(rng.below(3)).unwrap_or(0),
            whole: rng.below(4) != 0,
            ran_s: rng.pick(&[1, 200, 4000]).unwrap_or(1),
            lines: 2,
        },
        1 => TaskFact::Stop { id },
        2 => TaskFact::NotStarted {
            id,
            why: "no room".into(),
        },
        3 => TaskFact::Clock {
            id,
            ran_s: rng.pick(&[5, 60, 28_800]).unwrap_or(5),
        },
        4 => TaskFact::Heard {
            call: rng.pick(&outside.running)?,
            id,
        },
        other => TaskFact::Ask {
            call: rng.pick(&outside.running)?,
            id,
            stop: other == 5,
        },
    })
}

/// One event the outside might send now; most matter, some are late or wrong.
fn next(engine: &Engine, outside: &mut Outside, rng: &mut Rng) -> Option<Event> {
    let agents = engine.agents();
    let agent = rng.pick(&agents).unwrap_or(AgentId::MAIN);
    Some(match rng.below(32) {
        0..=7 => {
            let (agent, site, consult, call) = rng.pick(&outside.consults)?;
            outside.consults.retain(|one| one.2 != consult);
            Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            }
        }
        8..=12 => {
            let calls = (0..=rng.below(2))
                .map(|_| {
                    let kind = if rng.below(5) == 0 {
                        Kind::Spawn
                    } else {
                        Kind::Shell
                    };
                    run_call(kind, rng)
                })
                .collect();
            let asking: Vec<AgentId> = (agents.iter().copied())
                .filter(|agent| engine.phase(*agent) == Some(Phase::Model))
                .collect();
            Event::ModelCalls {
                agent: rng.pick(&asking)?,
                calls,
            }
        }
        13..=18 => start(rng.pick(&outside.running)?, rng),
        19 => {
            let call = rng.pick(&outside.running)?;
            outside.running.retain(|one| *one != call);
            Event::ToolReturned {
                call,
                outcome: Outcome {
                    did: Vec::new(),
                    status: Status::Ok,
                    text: "started".into(),
                    receipt: Receipt {
                        record: None,
                        source: None,
                        coverage: Coverage::Unknown,
                        lines: None,
                    },
                },
            }
        }
        20..=22 => Event::Task(Box::new(task_fact(outside, rng)?)),
        23 => Event::ModelDone { agent },
        24 if rng.below(3) == 0 => Event::Interrupt { agent },
        25 if rng.below(12) == 0 => Event::SessionEnd { how: None },
        26 if rng.below(6) == 0 => Event::Resumed,
        _ => Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
        },
    })
}

/// What holds of any roster the engine can reach.
fn lawful(engine: &Engine) {
    let tasks = engine.tasks();
    let ids: BTreeSet<u64> = tasks.iter().map(|held| held.task.id).collect();
    assert_eq!(ids.len(), tasks.len(), "a number used twice");
    let running: Vec<&Held> = tasks.iter().filter(|held| takes(held.task)).collect();
    assert!(running.len() <= 4);
    for held in &running {
        let own = running
            .iter()
            .filter(|one| one.task.owner == held.task.owner);
        assert!(own.count() <= 2);
    }
}

/// How often each thing happened, so the sequences are known to reach it.
#[derive(Default, Debug)]
struct Seen {
    started: usize,
    refused: usize,
    killed: usize,
    shown: usize,
    ends: BTreeSet<String>,
}

fn played(seed: u64, seen: &mut Seen) {
    let mut rng = Rng(seed);
    let (mut engine, commands) = Engine::new();
    let mut outside = Outside::default();
    outside.heard(&commands);
    let mut events = Vec::new();
    let mut rosters = vec![engine.tasks().to_vec()];
    for _ in 0..400 {
        let Some(event) = next(&engine, &mut outside, &mut rng) else {
            continue;
        };
        outside.heard(&engine.step(event.clone()));
        events.push(event);
        rosters.push(engine.tasks().to_vec());
        lawful(&engine);
    }
    for order in &outside.orders {
        match order {
            TaskOrder::Start { .. } => seen.started += 1,
            TaskOrder::Refused { .. } => seen.refused += 1,
            TaskOrder::Kill { .. } => seen.killed += 1,
            TaskOrder::Show { .. } => seen.shown += 1,
        }
    }
    for held in engine.tasks() {
        if let State::Ended(how) = held.task.state {
            seen.ends
                .insert(format!("{how:?}").chars().take(6).collect());
        }
    }
    // A cut after every line: what is on disk gives the roster the session
    // had then, and a resume of it leaves nothing running.
    for (at, roster) in rosters.iter().enumerate() {
        let (mut again, _) = replay::replay(events.iter().take(at).cloned());
        assert_eq!(again.tasks(), roster.as_slice(), "seed {seed}, line {at}");
        for event in replay::close(&again) {
            again.step(event);
        }
        assert!(
            again.tasks().iter().all(|held| !takes(held.task)),
            "seed {seed}, line {at}: a task still runs after the resume"
        );
        lawful(&again);
    }
}

#[test]
fn a_replay_cut_at_any_line_holds_the_tasks_the_session_held() {
    let mut seen = Seen::default();
    for seed in 1..=60 {
        played(seed, &mut seen);
    }
    assert!(seen.started > 100, "{seen:?}");
    assert!(seen.refused > 20, "{seen:?}");
    assert!(seen.killed > 20, "{seen:?}");
    assert!(seen.ends.len() >= 7, "{seen:?}");
    assert!(seen.shown > 10, "{seen:?}");
}

/// A session that starts no task is closed and resumed as before.
#[test]
fn a_session_with_no_task_has_nothing_of_one_to_close() {
    let (mut engine, _) = Engine::new();
    engine.step(Event::SessionEnd { how: None });
    assert_eq!(replay::close(&engine), []);
}

fn send(engine: &mut Engine, outside: &mut Outside, event: Event) {
    outside.heard(&engine.step(event));
}

/// Pass every site that waits.
fn answer(engine: &mut Engine, outside: &mut Outside) {
    for (agent, site, consult, call) in std::mem::take(&mut outside.consults) {
        let event = Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        };
        send(engine, outside, event);
    }
}

/// A session whose call to leave a command running was admitted and then
/// could not be carried out.
fn failed_to_start() -> (Engine, Outside, CallId) {
    let (mut engine, commands) = Engine::new();
    let mut outside = Outside::default();
    outside.heard(&commands);
    let prompt = Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    };
    send(&mut engine, &mut outside, prompt);
    answer(&mut engine, &mut outside);
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = r#"{"background":true}"#.into();
    let calls = Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![run],
    };
    send(&mut engine, &mut outside, calls);
    answer(&mut engine, &mut outside);
    let running = outside.running[0];
    let start = TaskFact::Start {
        call: running,
        contained: true,
        ignored: Vec::new(),
        bounds: Bounds::default(),
    };
    send(&mut engine, &mut outside, Event::Task(Box::new(start)));
    let failed = TaskFact::NotStarted {
        id: 1,
        why: "no room".into(),
    };
    send(&mut engine, &mut outside, Event::Task(Box::new(failed)));
    (engine, outside, running)
}

/// A start that failed is told by the starting call's result, and not
/// before: cut off in between, it is noted like any other end.
#[test]
fn a_failed_start_is_told_when_the_calls_result_is_released() {
    let (mut engine, mut outside, call) = failed_to_start();
    assert!(!engine.tasks()[0].task.told, "told before it was heard");
    let outcome = Outcome {
        did: Vec::new(),
        status: Status::Error,
        text: "not started: no room".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    };
    let returned = Event::ToolReturned { call, outcome };
    send(&mut engine, &mut outside, returned);
    answer(&mut engine, &mut outside);
    assert!(engine.tasks()[0].task.told);

    let (mut engine, mut outside, _) = failed_to_start();
    for event in replay::close(&engine) {
        send(&mut engine, &mut outside, event);
    }
    assert!(!engine.tasks()[0].task.told, "a cut call told its agent");
}

mod asks;
mod cut;
mod told;
mod wake;
