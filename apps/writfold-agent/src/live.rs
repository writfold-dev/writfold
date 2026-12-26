//! A real session's engine, on its own thread (#454). The terminal never
//! waits on a model, a tool or Core: it sends events through a channel and
//! draws the views that come back. The worker builds everything it owns
//! inside its own thread (the policy holds non-`Send` state), pumps the
//! engine until it is quiet, then waits for the next event or the clock.
//! After each main turn, a context that has reached the limit asks for a
//! compaction (`native::compact::due`, proved; a zero limit never does).
use crate::{
    cancels::Cancels,
    core_policy::CorePolicy,
    session::{self, Where},
};
use std::collections::VecDeque;
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use writfold_core::native::compact;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, ModelChoice, View},
    id::AgentId,
    port::Model,
    turn::Ended,
};

/// How long an idle worker waits before it lets the engine's clock move.
const IDLE: Duration = Duration::from_millis(250);

/// A job on a report draft, and where its answer goes.
pub type Asked = (reports::Job, Sender<reports::Said>);

/// What the terminal tells the worker.
pub enum Msg {
    Event(Event),
    /// Load this skill for the main agent (#851).
    Load(String),
    /// The words after `/work` (#1293).
    Work(String),
    /// The goal's box approved, or `/goal done` and `drop` (#1600).
    Goal(goal::Op),
    /// Send or settle a report draft, and say what came of it (#890).
    Report(Asked),
    /// The session is over: close it through its own site.
    Quit,
}

mod goal;
pub use goal::Op as GoalOp;
use hear::{Ear, hear};
use report::Facts;

/// How the worker makes its model, inside its own thread, and the flag
/// that stops a request in flight.
pub type Make =
    Box<dyn FnOnce(crate::provider::Sink) -> Result<(Box<dyn Model>, Arc<Cancels>), String> + Send>;

/// What the worker hands back when it is up.
type Started = Result<(Arc<Cancels>, Arc<crate::tools::run::stops::Stops>, Facts), String>;

/// A running session.
pub struct Live {
    pub to: Sender<Msg>,
    pub views: Receiver<Vec<View>>,
    /// Per agent: stopping one ends its request in flight and no other's.
    pub cancel: Arc<Cancels>,
    /// The running commands, stoppable from the terminal's thread while
    /// the engine's is blocked in one (#529).
    pub stops: Arc<crate::tools::run::stops::Stops>,
    /// What the session started with, for `/status`, `/skills`, `/agents`.
    pub facts: Facts,
    /// The start site has answered: the worker hears what is sent (#927).
    pub up: Arc<AtomicBool>,
    worker: JoinHandle<io::Result<Option<Ended>>>,
}

impl Live {
    /// Start the session: `Err` says why it could not (a model that cannot
    /// be made, a policy that cannot be read, a run that cannot resume).
    pub fn spawn(at: Where, make: Make, limit: u64) -> io::Result<Live> {
        let (to, from) = mpsc::channel();
        let (seen, views) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let up = Arc::new(AtomicBool::new(false));
        let quiet = up.clone();
        let worker =
            std::thread::spawn(move || work(at, make, limit, (from, seen), (ready, quiet)));
        let (cancel, stops, facts) = started
            .recv()
            .map_err(|why| {
                io::Error::other(format!("the session thread ended before it started: {why}"))
            })?
            .map_err(io::Error::other)?;
        Ok(Live {
            to,
            views,
            cancel,
            stops,
            facts,
            up,
            worker,
        })
    }

    /// Close the session and say how the main turn ended.
    pub fn finish(self) -> io::Result<Option<Ended>> {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a closed channel means the receiver has gone, and there is no one left to tell"
        )]
        let _ = self.to.send(Msg::Quit);
        self.worker.join().map_err(|why| {
            io::Error::other(format!(
                "the session thread stopped unexpectedly: {}",
                panic_text(&*why)
            ))
        })?
    }
}

/// What a panicked thread said, for the message that reports it.
pub(crate) fn panic_text(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("it gave no message")
}

/// What the host does about what happened: a rewind is told to the policy,
/// the branch is said again after a call that may have moved it, and a
/// journal that failed, which is Writfold's fault, is drafted (#891).
fn follow(
    views: &mut Vec<View>,
    at: &Where,
    (policy, file): (&mut CorePolicy, &mut crate::journal::FileJournal),
) {
    let place = crate::faults::Place::of(at);
    views.extend(
        file.broke()
            .and_then(|at| crate::faults::journal(&place, at)),
    );
    // What an answer of the operator's ended, and what open went on over,
    // is shown at once (#1542).
    views.append(&mut policy.attempts.shown);
    if (views.iter()).any(|view| matches!(view, View::Rewound { .. })) {
        policy.rewound();
    }
    if (views.iter()).any(|view| matches!(view, View::CallFinished { .. })) {
        views.push(View::Branch(crate::start::branch(&at.cwd)));
    }
}

/// The operator loads a skill: what it said, or why it was not loaded.
fn load(policy: &mut CorePolicy, skill: String) -> Event {
    match policy.operator_load(&skill) {
        Ok(text) => Event::Loaded { skill, text },
        Err(text) => Event::Settled { text },
    }
}

/// Whether a batch of views ends the main turn, and how.
fn main_ended(views: &[View]) -> Option<Ended> {
    views.iter().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    })
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "a closed channel means the receiver has gone, and there is no one left to tell"
)]
fn work(
    at: Where,
    make: Make,
    limit: u64,
    (from, seen): (Receiver<Msg>, Sender<Vec<View>>),
    (ready, up): (Sender<Started>, Arc<AtomicBool>),
) -> io::Result<Option<Ended>> {
    let (mut model, cancel) = match make(sink(&seen)) {
        Ok(made) => made,
        Err(why) => {
            let _ = ready.send(Err(format!("cannot start the model: {why}")));
            return Ok(None);
        }
    };
    let opened = open(&at, &mut *model);
    let (mut policy, set, mut driver, mut engine, mut file, first) = match opened {
        Ok(opened) => opened,
        Err(why) => {
            let _ = ready.send(Err(why.to_string()));
            return Ok(None);
        }
    };
    let shown = first.into_iter().filter_map(|command| match command {
        Command::Show(view) => Some(view),
        _ => None,
    });
    let held = policy.goal.clone();
    // A resumed session shows the goal it still holds; nothing is started.
    let resumed = held.open().map(|stated| View::Injected {
        agent: AgentId::MAIN,
        source: writfold_harness_view::goal::OPEN.to_owned(),
        text: stated.encode(),
    });
    let _ = seen.send(shown.chain(resumed).collect());
    let mut tree = tree::Watch::over(&at.cwd, seen.clone());
    let mut told = session::instruct(&at, &engine, &mut driver, (&mut *model, &mut policy));
    let facts = report::facts(&at, &policy, &set, (&told, engine.applied() > 0));
    let _ = ready.send(facts.map(|facts| (cancel.clone(), set.run.stops.clone(), facts)));
    crate::profiles::tell((&at.kb, &at.cwd), &mut driver);
    driver.push(Event::SessionStart);
    let began = Instant::now();
    let (mut ended, mut closing) = (None, false);
    // What the operator sent that waits for the turn to end, in order.
    let mut later = VecDeque::new();
    // Rows of the goal that wait for the call or the turn's end they follow.
    let (mut running, mut waiting) = (false, Vec::new());
    loop {
        while let Ok(msg) = from.try_recv() {
            match msg {
                Msg::Goal(op) if running => {
                    if let Some(happened) = goal::take(op, &held, &seen, true) {
                        held.keep_unwritten(happened);
                    }
                }
                msg => hear(msg, &mut driver, &cancel, &mut later),
            }
        }
        // The policy is told the mode: in `open` it says what holds (#1542).
        policy.attempts.open = engine.mode() == writfold_harness::event::Mode::Open;
        let mut ports = Ports {
            model: &mut *model,
            policy: &mut policy,
            tools: &set,
            journal: Some(&mut file),
        };
        let ear = Ear {
            from: &from,
            seen: &seen,
            cancel: &cancel,
            later: &mut later,
            goal: (&held, running),
        };
        if let Some(mut views) = ear.pump(&mut driver, &mut engine, &mut ports) {
            follow(&mut views, &at, (&mut policy, &mut file));
            goal::follow(&mut views, &mut waiting, &held, &mut file);
            tree.follow(&views);
            running |= (views.iter())
                .any(|view| matches!(view, View::Prompt { agent, .. } if *agent == AgentId::MAIN));
            if let Some(how) = main_ended(&views) {
                running = false;
                ended = Some(how);
                stand(&policy, &mut file);
                views.extend(told.changed());
                if compact::due(engine.context(AgentId::MAIN), limit) && !closing {
                    driver.push(Event::Compact { asked: None });
                }
            }
            let _ = seen.send(views);
            continue;
        }
        if closing {
            stand(&policy, &mut file);
            break;
        }
        up.store(true, Ordering::SeqCst);
        match waited(later.pop_front(), &from, (&mut policy, &cancel)) {
            Next::Event(event) => driver.push(event),
            Next::Report(asked) => reports::send::answer(asked, &at, &mut policy, &mut file),
            Next::Work(words) => work_typed(&words, (&at, &set, &engine), (&mut driver, &seen)),
            Next::Goal(op) => {
                cancel.settle(AgentId::MAIN);
                goal::between(op, (&held, &mut file), (&mut driver, &seen));
            }
            Next::Tick => driver.beat(millis(began), &engine),
            Next::Over => {
                driver.push(Event::SessionEnd { how: ended });
                closing = true;
            }
        }
    }
    Ok(ended)
}

/// How long the session has run, for the engine's clock.
fn millis(began: Instant) -> u64 {
    u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The words of a reply, painted as they arrive: views from the wire, never
/// events, never journaled.
fn sink(seen: &Sender<Vec<View>>) -> crate::provider::Sink {
    let words = seen.clone();
    Arc::new(move |agent, text| {
        let text = text.to_owned();
        drop(words.send(vec![View::Delta { agent, text }]));
    })
}

/// What a quiet worker does next.
enum Next {
    Event(Event),
    Report(Asked),
    Work(String),
    Goal(goal::Op),
    Tick,
    Over,
}

/// The next thing the operator sent, or a tick when nothing comes.
fn waited(
    kept: Option<Msg>,
    from: &Receiver<Msg>,
    (policy, cancel): (&mut CorePolicy, &Cancels),
) -> Next {
    match kept.map_or_else(|| from.recv_timeout(IDLE), Ok) {
        Ok(Msg::Event(event)) => {
            if let Event::Prompt { agent, .. } | Event::Interrupt { agent } = &event {
                cancel.settle(*agent);
            }
            Next::Event(event)
        }
        Ok(Msg::Load(id)) => Next::Event(load(policy, id)),
        Ok(Msg::Report(asked)) => Next::Report(asked),
        Ok(Msg::Work(words)) => Next::Work(words),
        Ok(Msg::Goal(op)) => Next::Goal(op),
        Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => Next::Over,
        Err(RecvTimeoutError::Timeout) => Next::Tick,
    }
}

/// What the operator typed after `/work`: the folder it names is resolved
/// and looked at here, and the engine decides.
fn work_typed(
    words: &str,
    (at, set, engine): (&Where, &crate::tools::CoreTools, &Engine),
    (driver, seen): (&mut Driver, &Sender<Vec<View>>),
) {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let roots = set.run.roots.now();
    let session = crate::work::Session {
        tree: &at.cwd,
        kb: &at.kb,
        home: home.as_deref(),
        roots: &roots,
    };
    match crate::work::typed(words, session) {
        Ok(ask) => {
            let (text, done) = crate::work::used(&ask, &at.cwd);
            let linked = crate::work::linked(&ask, session, engine.may_contain());
            for text in text.into_iter().chain(linked) {
                let agent = AgentId::MAIN;
                drop(seen.send(vec![View::Notice { agent, text }]));
            }
            if !done {
                driver.push(Event::Work(ask));
            }
        }
        Err(text) => {
            let notice = View::Notice {
                agent: AgentId::MAIN,
                text,
            };
            drop(seen.send(vec![notice]));
        }
    }
}

/// Say in the journal where the session stands now (#849). A journal that
/// cannot be written refuses every later intent by itself.
#[expect(
    clippy::let_underscore_must_use,
    reason = "the journal keeps its own failure and refuses what follows it"
)]
fn stand(policy: &CorePolicy, file: &mut crate::journal::FileJournal) {
    let _ = file.stand(policy.stands());
}

type Opened = (
    CorePolicy,
    crate::tools::CoreTools,
    Driver,
    writfold_harness::engine::Engine,
    crate::journal::FileJournal,
    Vec<Command>,
);

/// What a session owns: its policy and tools, and its engine resumed from
/// its journal, the model's conversation with it. What the resume found is
/// said after the transcript.
fn open(at: &Where, model: &mut dyn Model) -> io::Result<Opened> {
    let mut policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    policy.run = Some(at.run.clone());
    crate::faults::watch(crate::faults::Place::of(at));
    let set = session::tool_set(at, &policy);
    session::attach(&set.kb, &at.run).map_err(io::Error::other)?;
    let mut driver = Driver::default();
    let mut found = Vec::new();
    let (engine, mut first, file) =
        session::journaled(&policy, &at.session, &mut driver, (model, &mut found, true))?;
    let found = String::from_utf8_lossy(&found);
    let lines = found.lines().map(str::to_owned);
    let start = session::refreshed(at).into_iter();
    let said = start.chain(session::exposed(at, &engine));
    first.extend(lines.chain(said).map(|text| {
        Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text,
        })
    }));
    first.push(Command::Show(View::Branch(crate::start::branch(&at.cwd))));
    session::configure(&mut driver, at, &set, (false, engine.applied() > 0))?;
    session::resume_work(&engine, &mut driver, &set, at);
    Ok((policy, set, driver, engine, file, first))
}

/// What the command line asks of a session: its project instructions read,
/// and its mode.
pub type StartWords = (bool, Option<writfold_core::native::approval::Mode>);

/// A real session in this terminal: the provider's model behind the same
/// engine, policy and tools, the key from the environment or the stored sign-in.
pub fn interactive(
    root: std::path::PathBuf,
    run: String,
    ((choice, ids), session, (instructions, mode), work): (
        (ModelChoice, Vec<String>),
        Option<String>,
        StartWords,
        Vec<String>,
    ),
    tape: crate::provider::Tape,
) -> io::Result<u8> {
    if !std::io::IsTerminal::is_terminal(&io::stdin())
        || !std::io::IsTerminal::is_terminal(&io::stdout())
    {
        return Err(io::Error::other(
            "the interactive session needs a terminal; give --prompt for one turn",
        ));
    }
    // Zero turns the cut that nobody asks for off.
    let limit = crate::provider::due_at(
        std::env::var("WRITFOLD_COMPACT_AT")
            .ok()
            .and_then(|text| text.trim().parse().ok()),
        crate::standings::compact_at(std::env::home_dir().as_deref()),
        &choice.id,
    );
    let source = crate::auth::Source::standard(crate::auth::OPENAI, Some(root.clone()));
    let at = Where {
        kb: root,
        run,
        cwd: std::env::current_dir()?,
        session: session.unwrap_or_else(crate::launch::fresh_session),
        clock: None,
        instructions,
        work,
        mode,
    };
    if let Some(why) = session::moded::mode_refused(&at, true)? {
        return Err(io::Error::other(why));
    }
    let made_from = source.clone();
    let record = at.record();
    let kept = record.clone();
    let replayed = tape.replaying();
    let reported = Reported::default();
    let heard = reported.clone();
    let make = move |choice: ModelChoice| {
        let made = (tape.clone(), made_from.clone(), heard.clone());
        maker(choice, made, record.clone())
    };
    play::play(
        at,
        &make,
        limit,
        (choice, ids),
        (source, kept, replayed, reported),
    )
}

use crate::providers::reported::Reported;
use made::maker;
mod hear;
mod looks;
mod made;
mod models;
mod offer;
pub mod play;
mod report;
mod reports;
mod sessions;
mod signin;
pub(crate) mod tree;

#[cfg(test)]
mod tests;
