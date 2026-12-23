//! The roster of background tasks (#989): each fact applied through
//! `native::task`, and a replay of any prefix of what was applied holds the
//! same roster as the session that ran.
use crate::engine::{Engine, tasks::Held, tasks::LIFE_S, tasks::LIMITS};
use crate::event::{Command, Event, TaskFact, TaskOrder, Wanted};
use crate::id::{AgentId, CallId, Consult};
use crate::replay;
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::Phase;
use std::collections::BTreeSet;
use writfold_core::native::run::Reach;
use writfold_core::native::task::{State, takes};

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

fn run_call(subject: &str, kind: Kind) -> Wanted {
    Wanted {
        tool: if kind == Kind::Spawn { "spawn" } else { "run" }.into(),
        kind,
        subject: subject.into(),
        args: "task".into(),
        net: false,
        shows: Vec::new(),
    }
}

fn start(call: CallId, rng: &mut Rng) -> Event {
    Event::Task(Box::new(TaskFact::Start {
        call,
        contained: rng.below(8) != 0,
        reach: Reach {
            write: rng.below(2) == 0,
            network: rng.below(4) == 0,
            folders: false,
            outside: rng.below(12) == 0,
        },
        approved: rng.below(2) == 0,
        writes_named: rng.below(12) == 0,
        ignored: vec!["target".into(), "node_modules".into()],
    }))
}

/// One event the outside might send now; most matter, some are late or wrong.
fn next(engine: &Engine, outside: &mut Outside, rng: &mut Rng) -> Option<Event> {
    let agents = engine.agents();
    let agent = rng.pick(&agents).unwrap_or(AgentId::MAIN);
    let id = 1 + rng.below(8);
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
                    if rng.below(5) == 0 {
                        run_call("worker", Kind::Spawn)
                    } else {
                        run_call("npm run dev", Kind::Shell)
                    }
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
        20 => Event::Task(Box::new(TaskFact::Exited {
            id,
            code: i32::try_from(rng.below(3)).unwrap_or(0),
            whole: rng.below(4) != 0,
        })),
        21 => Event::Task(Box::new(TaskFact::Stop {
            id,
            by: (rng.below(2) == 0).then_some(agent),
        })),
        22 => Event::Task(Box::new(TaskFact::Clock {
            id,
            ran_s: if rng.below(3) == 0 { LIFE_S } else { 5 },
        })),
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
    assert!(running.len() <= LIMITS.session);
    for held in &running {
        let own = running
            .iter()
            .filter(|one| one.task.owner == held.task.owner);
        assert!(own.count() <= LIMITS.agent);
    }
}

/// How often each thing happened, so the sequences are known to reach it.
#[derive(Default, Debug)]
struct Seen {
    started: usize,
    refused: usize,
    killed: usize,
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
    assert!(seen.ends.len() >= 6, "{seen:?}");
}

/// A session that starts no task is closed and resumed as before.
#[test]
fn a_session_with_no_task_has_nothing_of_one_to_close() {
    let (mut engine, _) = Engine::new();
    engine.step(Event::SessionEnd { how: None });
    assert_eq!(replay::close(&engine), []);
}
