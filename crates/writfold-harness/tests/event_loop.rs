//! Subagents do not wait for each other (#1837), by the order of what
//! happened and not by a clock. Every wait here has an end, so that a driver
//! that holds an answer fails these tests and does not hang them.
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use writfold_harness::{
    claim::Claims,
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, Released, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy},
    port::{Flight, Landed, Model, ModelStep, Tools},
    replay::replay,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Act, Places, Wants},
};

const SLOW: AgentId = AgentId(1);
const QUICK: AgentId = AgentId(2);
/// How long a wait lasts before the test goes on to fail.
const GIVE_UP: Duration = Duration::from_secs(3);

/// What happened, in order, for every thread of a session.
#[derive(Default)]
struct Log {
    seen: Mutex<Vec<String>>,
    grew: Condvar,
}

impl Log {
    fn say(&self, what: impl Into<String>) {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.push(what.into());
        self.grew.notify_all();
    }

    fn wait(&self, what: &str) {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let missing = |seen: &mut Vec<String>| !seen.iter().any(|row| row == what);
        drop(self.grew.wait_timeout_while(seen, GIVE_UP, missing));
    }

    fn rows(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.clone()
    }

    fn at(&self, what: &str) -> Option<usize> {
        self.rows().iter().position(|row| row == what)
    }
}

/// One answer: what it waits for, and what it then says.
type Answer = (Option<&'static str>, Vec<ModelStep>);

#[derive(Default)]
struct Gated {
    log: Arc<Log>,
    scripts: BTreeMap<AgentId, VecDeque<Answer>>,
    asked: BTreeMap<AgentId, usize>,
    /// When set only the quick child's first answer goes out, and the edge
    /// delivers the job itself on the first wait beside the running tool.
    deliver: Option<std::sync::mpsc::Sender<Box<dyn FnOnce() + Send>>>,
}

impl Model for Gated {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        match self.start(agent, released) {
            Flight::Here(steps) => steps,
            Flight::Away(perform) => self.land(agent, perform()),
        }
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        if let Some(send) = &self.deliver {
            assert!(send.send(job).is_ok());
        } else {
            std::thread::spawn(job);
        }
    }

    fn start(&mut self, agent: AgentId, _: &[Released]) -> Flight {
        let number = self.asked.entry(agent).or_default();
        *number += 1;
        let name = format!("{}#{number}", agent.0);
        let script = self.scripts.get_mut(&agent).and_then(VecDeque::pop_front);
        let (after, steps) = script.unwrap_or((None, vec![ModelStep::Done]));
        self.log.say(format!("sent {name}"));
        if self.deliver.is_some() && (agent != QUICK || *number != 1) {
            return Flight::Here(steps);
        }
        let log = self.log.clone();
        Flight::Away(Box::new(move || {
            if let Some(what) = after {
                log.wait(what);
            }
            log.say(format!("answered {name}"));
            Landed::Steps(steps)
        }))
    }

    fn land(&mut self, agent: AgentId, landed: Landed) -> Vec<ModelStep> {
        self.log.say(format!("landed {}", agent.0));
        match landed {
            Landed::Steps(steps) => steps,
            Landed::Wire(_) => vec![ModelStep::Failed("unexpected wire answer".into())],
        }
    }

    fn withdraw(&mut self, agent: AgentId) {
        self.log.say(format!("withdrawn {}", agent.0));
    }
}

/// A tool that logs its start and its end; `after` holds it in between.
struct Logged {
    name: &'static str,
    kind: Kind,
    after: Option<&'static str>,
    log: Arc<Log>,
}

impl Tool for Logged {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        let act = match self.kind {
            Kind::Shell => Act::Run,
            _ => Act::Read,
        };
        Ok(Wants::one(act))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
        self.log.say(format!("{} starts", self.name));
        if let Some(what) = self.after {
            self.log.wait(what);
        }
        self.log.say(format!("{} ends", self.name));
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: call.subject.clone(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

struct Two(Logged, Logged);

impl Tools for Two {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        let both = [&self.0, &self.1];
        let found = both.into_iter().find(|tool| tool.name == name);
        found.map(|tool| tool as &dyn Tool)
    }
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

fn answered(mut steps: Vec<ModelStep>) -> Vec<ModelStep> {
    steps.push(ModelStep::Done);
    steps
}

/// The main agent starts the two children and then says nothing more.
fn parent() -> VecDeque<Answer> {
    let spawn = |name, args| call("spawn", Kind::Spawn, name, args);
    let both = vec![
        spawn("slow", r#"{"task":"a","write":true}"#),
        spawn("quick", "b"),
    ];
    VecDeque::from([(None, answered(both))])
}

struct Ran {
    log: Arc<Log>,
    journal: MemoryJournal,
    shown: Vec<View>,
}

fn tools(log: &Arc<Log>, release: Option<&'static str>) -> Two {
    let tool = |name, kind, after| Logged {
        name,
        kind,
        after,
        log: log.clone(),
    };
    Two(
        tool("run", Kind::Shell, release),
        tool("read", Kind::Read, None),
    )
}

/// One session to its end, with `run` held until `release`.
fn session(release: Option<&'static str>, slow: Vec<Answer>, quick: Vec<Answer>) -> Ran {
    let log = Arc::new(Log::default());
    let mut model = Gated {
        log: log.clone(),
        ..Gated::default()
    };
    model.scripts.insert(AgentId::MAIN, parent());
    model.scripts.insert(SLOW, slow.into());
    model.scripts.insert(QUICK, quick.into());
    let tools = tools(&log, release);
    let (mut engine, initial) = Engine::new();
    let mut policy = MockPolicy::default();
    let mut journal = MemoryJournal::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut shown = views(initial);
    shown.extend(driver.settle(&mut engine, &mut ports, 1_000));
    assert!(driver.idle(), "the session ran out of test fuel");
    Ran {
        log,
        journal,
        shown,
    }
}

fn text(of: &str) -> Vec<ModelStep> {
    answered(vec![ModelStep::Text(of.into())])
}

fn read(of: &str) -> Vec<ModelStep> {
    answered(vec![call("read", Kind::Read, of, "")])
}

fn before(log: &Log, first: &str, then: &str) -> bool {
    matches!((log.at(first), log.at(then)), (Some(a), Some(b)) if a < b)
}

#[test]
fn a_quick_child_is_not_held_by_a_slow_siblings_answer() {
    let ran = session(
        None,
        vec![(Some("sent 2#2"), text("slow is done"))],
        vec![(None, read("a")), (None, text("quick is done"))],
    );
    let log = &ran.log;
    assert!(before(log, "sent 2#2", "answered 1#1"), "{:?}", log.rows());
    assert_replay(ran);
}

/// One child runs a command that ends when the other's next request is out.
/// The other's first answer asks for more calls than a step holds, which is
/// answered with no site and no tool.
fn beside_a_command() -> Ran {
    let command = answered(vec![call("run", Kind::Shell, "make", "")]);
    let too_many: Vec<ModelStep> = (0..=writfold_core::native::batch::MAX_CALLS)
        .map(|at| call("read", Kind::Read, &at.to_string(), ""))
        .collect();
    session(
        Some("sent 2#2"),
        vec![(None, command), (None, text("built"))],
        vec![
            // As the adapter writes it: a response with calls has no `Done`.
            (Some("run starts"), too_many),
            (None, read("b")),
            (None, text("quick is done")),
        ],
    )
}

#[test]
fn a_request_leaves_while_a_siblings_command_runs() {
    let ran = beside_a_command();
    let log = &ran.log;
    assert!(before(log, "sent 2#2", "run ends"), "{:?}", log.rows());
    assert!(before(log, "run ends", "read starts"), "{:?}", log.rows());
    let reads = log
        .rows()
        .iter()
        .filter(|row| *row == "read starts")
        .count();
    assert_eq!(reads, 1);
}

#[test]
fn a_replay_of_that_journal_shows_the_same() {
    assert_replay(beside_a_command());
}

fn views(commands: Vec<Command>) -> Vec<View> {
    commands
        .into_iter()
        .filter_map(|command| match command {
            Command::Show(view) => Some(view),
            _ => None,
        })
        .collect()
}

fn assert_replay(mut ran: Ran) {
    let (_, commands) = replay(ran.journal.events);
    // The live driver also shows what the policy says is owed. Those rows
    // are not engine commands and replay does not consult the policy.
    ran.shown.retain(|view| !matches!(view, View::Owes { .. }));
    assert_eq!(views(commands), ran.shown);
}

#[path = "event_loop/interrupted.rs"]
mod interrupted;

/// Deliver the answer, then optionally stop either during the sibling's
/// command or just after the first pump following its return.
fn deferred(stop: bool, after: bool) -> (Arc<Log>, Vec<Event>) {
    use writfold_harness::drive::{Aside, Heard};
    let log = Arc::new(Log::default());
    let (send, jobs) = std::sync::mpsc::channel();
    let mut model = Gated {
        log: log.clone(),
        deliver: Some(send),
        ..Gated::default()
    };
    let run = vec![call("run", Kind::Shell, "make", "")];
    let ask = vec![
        ModelStep::Usage(writfold_harness::event::Used::of(123)),
        ModelStep::Text("asking".into()),
        call("ask", Kind::Ask, "Which?", ""),
    ];
    model.scripts.insert(AgentId::MAIN, parent());
    model.scripts.insert(SLOW, VecDeque::from([(None, run)]));
    model.scripts.insert(QUICK, VecDeque::from([(None, ask)]));
    let tools = tools(&log, Some("release"));
    let (mut engine, _) = Engine::new();
    let (mut journal, mut policy) = (MemoryJournal::default(), MockPolicy::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (ring, rung) = std::sync::mpsc::channel();
    let mut heard = |_| {
        if let Ok(job) = jobs.try_recv() {
            log.wait("run starts");
            job();
        } else if stop && !after && log.at("stop").is_none() {
            log.say("stop");
            return Heard::Event(Event::Interrupt {
                agent: AgentId::MAIN,
            });
        } else {
            log.say("release");
            assert!(rung.recv_timeout(GIVE_UP).is_ok());
        }
        Heard::Woken
    };
    let mut aside = Aside {
        heard: &mut heard,
        show: &mut |_| {},
        wake: Arc::new(move || {
            ring.send(()).ok();
        }),
        now: &mut || 0,
    };
    let mut returned = false;
    for _ in 0..500 {
        if driver
            .pump_beside(&mut engine, &mut ports, Some(&mut aside))
            .is_none()
        {
            break;
        }
        if stop && after && returned && log.at("stop").is_none() {
            log.say("stop");
            driver.interrupt(AgentId::MAIN);
        }
        returned = log.at("run ends").is_some();
    }
    assert!(driver.idle());
    assert!(
        before(&log, "run starts", "answered 2#1") && before(&log, "answered 2#1", "release"),
        "{:?}",
        log.rows()
    );
    (log, journal.events)
}

#[test]
fn a_stop_discards_the_answer_deferred_beside_a_siblings_command() {
    let (log, events) = deferred(true, false);
    assert!(before(&log, "answered 2#1", "stop") && before(&log, "stop", "run ends"));
    assert!(
        log.at("withdrawn 2").is_some() && log.at("landed 2").is_none(),
        "{:?}",
        log.rows()
    );
    assert!(
        !events.iter().any(|e| matches!(
            e,
            Event::ModelUsage { agent: QUICK, .. }
                | Event::ModelText { agent: QUICK, .. }
                | Event::ModelCalls { agent: QUICK, .. }
        )),
        "{events:?}"
    );
}

#[test]
fn a_deferred_answer_lands_after_the_command_in_the_order_written() {
    let (log, events) = deferred(false, false);
    assert!(before(&log, "run ends", "landed 2"), "{:?}", log.rows());
    let ordered = events.windows(3).any(|part| {
        matches!(part, [
            Event::ModelUsage { agent: QUICK, used, .. },
            Event::ModelText { agent: QUICK, text },
            Event::ModelCalls { agent: QUICK, .. },
        ] if used.total == Some(123) && text == "asking")
    });
    assert!(ordered, "{events:?}");
}
