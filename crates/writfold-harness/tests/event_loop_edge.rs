//! The event loop with an edge (#1837, #1828, #1829): a stop with requests
//! out, the clock an answer is stamped with, and a mode changed while a
//! call runs.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    mpsc::{Receiver, channel},
};
use std::time::{Duration, Instant};
use writfold_harness::{
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, Released, View},
    id::AgentId,
    mock::Canned,
    mock::{MemoryJournal, MockPolicy, MockTools},
    port::{Flight, Landed, Model, ModelStep},
    question::Question,
    tool::Kind,
};

/// The main agent answers at once with `first`. Every other agent's request
/// stays out until it is withdrawn.
#[derive(Default)]
struct Stuck {
    first: Vec<Vec<ModelStep>>,
    stops: Vec<(AgentId, Arc<AtomicBool>)>,
    out: Arc<AtomicUsize>,
    sent: Arc<AtomicUsize>,
}

impl Model for Stuck {
    fn next(&mut self, _: AgentId, _: &[Released]) -> Vec<ModelStep> {
        match self.first.is_empty() {
            true => vec![ModelStep::Text("done".into()), ModelStep::Done],
            false => self.first.remove(0),
        }
    }

    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        if agent == AgentId::MAIN {
            return Flight::Here(self.next(agent, released));
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.push((agent, stop.clone()));
        let out = self.out.clone();
        out.fetch_add(1, Ordering::SeqCst);
        self.sent.fetch_add(1, Ordering::SeqCst);
        Flight::Away(Box::new(move || {
            let began = Instant::now();
            while !stop.load(Ordering::SeqCst) && began.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(1));
            }
            out.fetch_sub(1, Ordering::SeqCst);
            Landed::Steps(vec![ModelStep::Text("too late".into()), ModelStep::Done])
        }))
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }

    fn withdraw(&mut self, agent: AgentId) {
        for (of, stop) in &self.stops {
            if *of == agent {
                stop.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// Pump until nothing is left, with an edge that says `typed` once `when`.
fn pumped(
    (driver, engine): (&mut Driver, &mut Engine),
    ports: &mut Ports<'_>,
    (mut typed, when): (Option<Event>, &dyn Fn() -> bool),
    now: &dyn Fn() -> u64,
) -> Vec<View> {
    let (ring, rung) = channel::<()>();
    let mut all = Vec::new();
    for _ in 0..500 {
        let ring = ring.clone();
        let mut heard = |_| heard(&mut typed, when, &rung);
        let mut late = Vec::new();
        let mut show = |views| late.extend::<Vec<View>>(views);
        let mut clock = || now();
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
            wake: Arc::new(move || {
                ring.send(()).ok();
            }),
            now: &mut clock,
        };
        let Some(views) = driver.pump_beside(engine, ports, Some(&mut aside)) else {
            break;
        };
        all.extend(late);
        all.extend(views);
    }
    all
}

fn heard(typed: &mut Option<Event>, when: &dyn Fn() -> bool, rung: &Receiver<()>) -> Heard {
    if when()
        && let Some(event) = typed.take()
    {
        return Heard::Event(event);
    }
    rung.recv_timeout(Duration::from_millis(10)).ok();
    Heard::Woken
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

fn prompt(text: &str) -> Event {
    Event::Prompt {
        agent: AgentId::MAIN,
        text: text.into(),
        blocks: Vec::new(),
    }
}

#[test]
fn a_stop_with_several_requests_out_leaves_nothing_running() {
    let spawn = |name| call("spawn", Kind::Spawn, name, "a task");
    let mut model = Stuck {
        first: vec![vec![spawn("one"), spawn("two"), spawn("three")]],
        ..Stuck::default()
    };
    let (out, sent) = (model.out.clone(), model.sent.clone());
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let tools = MockTools { tools: vec![] };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(prompt("go"));
    let stop = Event::Interrupt {
        agent: AgentId::MAIN,
    };
    let all_out = || sent.load(Ordering::SeqCst) == 3;
    pumped(
        (&mut driver, &mut engine),
        &mut ports,
        (Some(stop.clone()), &all_out),
        &|| 0,
    );
    assert_eq!(sent.load(Ordering::SeqCst), 3);
    assert_eq!(out.load(Ordering::SeqCst), 0, "a request is still out");
    assert!(driver.idle());
    driver.push(prompt("again"));
    let after = pumped(
        (&mut driver, &mut engine),
        &mut ports,
        (None, &|| false),
        &|| 0,
    );
    assert!(
        after
            .iter()
            .any(|v| matches!(v, View::Text { text, .. } if text == "done")),
        "{after:?}"
    );
    let at = journal.events.iter().position(|event| *event == stop);
    let behind = &journal.events[at.unwrap_or(0)..];
    let landed = behind
        .iter()
        .any(|event| matches!(event, Event::ModelText { agent, .. } if *agent != AgentId::MAIN));
    assert!(at.is_some() && !landed, "{behind:?}");
}

#[test]
fn a_question_after_a_slow_answer_stands_for_its_whole_wait() {
    let clock = Arc::new(AtomicU64::new(0));
    let question = Question {
        text: "Which one?".into(),
        options: vec![("a".into(), "one".into()), ("b".into(), "two".into())],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    let ask = call("ask", Kind::Ask, &question.text, &question.encode());
    let mut model = Slow {
        clock: clock.clone(),
        answer: Some(vec![ask]),
    };
    let (engine, _) = Engine::new();
    let mut engine = engine.with_ask_wait(Some(5_000));
    let mut policy = MockPolicy::default();
    let tools = MockTools {
        tools: vec![Canned {
            name: "ask",
            kind: Kind::Ask,
            replies: Vec::new(),
        }],
    };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(prompt("go"));
    pumped(
        (&mut driver, &mut engine),
        &mut ports,
        (None, &|| false),
        &|| clock.load(Ordering::SeqCst),
    );
    assert_eq!(engine.expires_at(), Some(65_000));
}

#[path = "event_loop_edge/resumed.rs"]
mod resumed;

/// An answer that takes a minute of the edge's clock.
struct Slow {
    clock: Arc<AtomicU64>,
    answer: Option<Vec<ModelStep>>,
}

impl Model for Slow {
    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }

    fn next(&mut self, _: AgentId, _: &[Released]) -> Vec<ModelStep> {
        self.answer.take().unwrap_or_default()
    }

    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        let (steps, clock) = (self.next(agent, released), self.clock.clone());
        Flight::Away(Box::new(move || {
            clock.fetch_add(60_000, Ordering::SeqCst);
            Landed::Steps(steps)
        }))
    }
}

/// What the host's policy was told, and when.
#[derive(Default)]
struct Told {
    policy: MockPolicy,
    rows: Arc<Mutex<Vec<String>>>,
}

impl writfold_harness::port::Policy for Told {
    fn consult(
        &mut self,
        asked: writfold_harness::port::Asked<'_>,
    ) -> writfold_harness::site::Verdict {
        if let Ok(mut rows) = self.rows.lock() {
            rows.push(format!("{:?}", asked.site));
        }
        self.policy.consult(asked)
    }

    fn mode(&mut self, shown: &writfold_harness::event::ModeShown) {
        if let Ok(mut rows) = self.rows.lock() {
            rows.push(format!("mode {:?}", shown.mode));
        }
    }
}

#[test]
fn a_mode_changed_while_requests_are_out_holds_for_the_next_verdict() {
    use writfold_harness::event::Mode;
    let spawn = call("spawn", Kind::Spawn, "one", "a task");
    let mut model = Stuck {
        first: vec![vec![spawn]],
        ..Stuck::default()
    };
    let sent = model.sent.clone();
    let (mut engine, _) = Engine::new();
    let mut policy = Told::default();
    let rows = policy.rows.clone();
    let tools = MockTools { tools: vec![] };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(prompt("go"));
    let out = || sent.load(Ordering::SeqCst) == 1;
    // The mode changes with the child's request out; then a stop ends it.
    let (ring, rung) = channel::<()>();
    let mut typed = vec![
        Event::Interrupt {
            agent: AgentId::MAIN,
        },
        Event::Mode(Mode::Auto),
    ];
    for _ in 0..100 {
        let ring = ring.clone();
        let mut heard = |_| match out().then(|| typed.pop()).flatten() {
            Some(event) => Heard::Event(event),
            None => {
                rung.recv_timeout(Duration::from_millis(10)).ok();
                Heard::Woken
            }
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut |_| {},
            wake: Arc::new(move || {
                ring.send(()).ok();
            }),
            now: &mut || 0,
        };
        if driver
            .pump_beside(&mut engine, &mut ports, Some(&mut aside))
            .is_none()
        {
            break;
        }
    }
    let rows = rows.lock().map(|rows| rows.clone()).unwrap_or_default();
    let changed = rows.iter().position(|row| row == "mode Auto");
    assert!(changed.is_some(), "{rows:?}");
}

#[test]
fn a_box_ends_at_its_time_while_a_childs_request_is_out() {
    let spawn = |name| call("spawn", Kind::Spawn, name, "a task");
    let question = Question {
        text: "Which one?".into(),
        options: vec![("a".into(), "one".into()), ("b".into(), "two".into())],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    let ask = call("ask", Kind::Ask, &question.text, &question.encode());
    let mut model = Stuck {
        first: vec![vec![spawn("one"), ask]],
        ..Stuck::default()
    };
    let out = model.out.clone();
    let (engine, _) = Engine::new();
    let mut engine = engine.with_ask_wait(Some(50));
    let mut policy = MockPolicy::default();
    let tools = MockTools {
        tools: vec![Canned {
            name: "ask",
            kind: Kind::Ask,
            replies: Vec::new(),
        }],
    };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(prompt("go"));
    let began = Instant::now();
    let now = || u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    let (ring, rung) = channel::<()>();
    let mut closed = false;
    for _ in 0..100 {
        let ring = ring.clone();
        // It waits as long as it is told, and has no timer of its own.
        let mut heard = |due: Option<u64>| {
            let wait = due.map_or(20_000, |at| at.saturating_sub(now()));
            match rung.recv_timeout(Duration::from_millis(wait)) {
                Ok(()) => Heard::Woken,
                Err(_) => Heard::Due,
            }
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut |_| {},
            wake: Arc::new(move || {
                ring.send(()).ok();
            }),
            now: &mut || now(),
        };
        let Some(views) = driver.pump_beside(&mut engine, &mut ports, Some(&mut aside)) else {
            break;
        };
        if views.iter().any(|v| matches!(v, View::Closed { .. })) {
            closed = true;
            break;
        }
    }
    assert!(closed, "the box stood open");
    assert_eq!(out.load(Ordering::SeqCst), 1, "the child's request");
}
