//! The session's goal (#1600, the goal RFC, step 0): what holds a turn to
//! the operator's stated end. Only the operator opens one and ends it, but
//! for a command the operator gave, which ends it by passing as the main
//! agent's last call. Nothing here decides a call, and nothing is drawn:
//! the words are `writfold_harness_view::goal`'s.
//!
//! The prompt line, the journal and the policy share it. What happened waits
//! here until the worker writes it to the journal and shows it.
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use writfold_harness::{
    did::Did,
    event::{Event, View},
    id::AgentId,
    question::{Choice, Question},
    tool::{Call, Kind, Outcome, Status},
};
use writfold_harness_view::goal::{END, SET, Stated};

/// The claim's three rows, the typed one aside.
const YES: (&str, &str) = ("Yes, it is reached", "the goal ends");
const NO: (&str, &str) = ("No, go on", "the work continues");

/// The box of the model's claim: the question is its reason, and the options
/// are the host's.
pub fn claim(reason: &str) -> Question {
    Question {
        text: reason.to_owned(),
        options: [YES, NO]
            .map(|(label, says)| (label.to_owned(), says.to_owned()))
            .to_vec(),
        many: false,
        typed: true,
        grant: false,
        claim: true,
    }
}

/// Whether a call is the model's claim that the goal is reached.
pub fn claims(call: &Call) -> bool {
    call.kind == Kind::Ask
        && Question::parse(&call.subject, &call.args).is_some_and(|question| question.claim)
}

/// How a goal ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    /// The command passed in this call, the main agent's last.
    Passed(u64),
    Said,
    Dropped,
}

/// What happened to the goal: a line of the journal and a row of the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Happened {
    /// `starts`: the approval's own prompt follows.
    Set {
        stated: Stated,
        starts: bool,
    },
    Ended(How),
}

impl Happened {
    /// The row the transcript shows for it.
    pub fn view(&self) -> View {
        let (source, text) = match self {
            Happened::Set { stated, .. } => (SET, stated.encode()),
            Happened::Ended(How::Passed(call)) => (END, format!("passed {call}")),
            Happened::Ended(How::Said) => (END, "said".to_owned()),
            Happened::Ended(How::Dropped) => (END, "dropped".to_owned()),
        };
        View::Injected {
            agent: AgentId::MAIN,
            source: source.to_owned(),
            text,
        }
    }
}

/// The command's last run, and what returned after it.
#[derive(Clone, Copy, Debug, Default)]
struct Witness {
    /// The call, its exit, and whether it passed.
    ran: Option<(u64, Option<i32>, bool)>,
    /// The first call that came after it.
    after: Option<u64>,
    /// The command ran, in a folder that is not the session's.
    elsewhere: Option<u64>,
}

impl Witness {
    /// Another call returned: a pass before it is not the last call.
    fn came(&mut self, record: u64) {
        if self.ran.is_some() {
            self.after.get_or_insert(record);
        }
    }
}

#[derive(Debug, Default)]
struct State {
    open: Option<Stated>,
    witness: Witness,
    /// The claim the operator picked yes for, as the engine's event named
    /// its request.
    yes: Option<u64>,
    happened: Vec<Happened>,
    /// Shown already, and still to be written.
    unwritten: Vec<Happened>,
}

/// Why a turn's end is refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Owed {
    pub words: String,
    /// What is missing, as the operator reads it.
    pub why: String,
    /// The ways on, as the model is told them.
    pub ways: String,
}

/// The goal of one session.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<State>>, Arc<AtomicBool>);

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether one is open, as the model's side reads it for each request.
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.1.clone()
    }

    pub fn open(&self) -> Option<Stated> {
        self.state().open.clone()
    }

    /// The goal a resumed session's journal holds. Nothing is written or
    /// started.
    pub fn restore(&self, stated: Option<Stated>) {
        self.1.store(stated.is_some(), Ordering::SeqCst);
        self.state().open = stated;
    }

    /// The operator approved one. A second changes nothing.
    pub fn set(&self, stated: Stated, starts: bool) -> Option<Happened> {
        let mut state = self.state();
        if state.open.is_some() {
            return None;
        }
        state.open = Some(stated.clone());
        self.1.store(true, Ordering::SeqCst);
        (state.witness, state.yes) = (Witness::default(), None);
        Some(Happened::Set { stated, starts })
    }

    /// The operator, or a passing command, ended it.
    pub fn end(&self, how: How) -> Option<Happened> {
        self.state().open.take()?;
        self.1.store(false, Ordering::SeqCst);
        Some(Happened::Ended(how))
    }

    /// Keep what happened where no call of the worker's can take it now.
    pub fn keep(&self, happened: Happened) {
        self.state().happened.push(happened);
    }

    /// Keep what was shown at once, for the journal.
    pub fn keep_unwritten(&self, happened: Happened) {
        self.state().unwritten.push(happened);
    }

    pub fn unwritten(&self) -> Vec<Happened> {
        std::mem::take(&mut self.state().unwritten)
    }

    /// What happened since this was last asked.
    pub fn happened(&self) -> Vec<Happened> {
        std::mem::take(&mut self.state().happened)
    }

    /// An event the engine applied: the operator's pick, read here and from
    /// no text.
    pub fn applied(&self, event: &Event) {
        // Every choice decides: the last one for a request is its answer.
        if let Event::OperatorChose { request, choice } = event {
            let mut state = self.state();
            if matches!(choice, Choice::Picks(picks) if picks.as_slice() == [1]) {
                state.yes = Some(request.0);
            } else if state.yes == Some(request.0) {
                state.yes = None;
            }
        }
    }

    /// The operator sent a prompt: a command that passed before it says
    /// nothing of the tree as it is now.
    pub fn prompted(&self) {
        self.state().witness = Witness::default();
    }

    /// A call of the main agent returned, recorded as `#record` as its own
    /// row says. `home`: it ran in the session's folder. The command's
    /// line, byte for byte, is the check; the yes of the operator on this
    /// claim's box ends the goal.
    pub fn returned(&self, record: u64, call: &Call, outcome: Option<&Outcome>, home: bool) {
        let request = outcome
            .and_then(|done| done.receipt.source.as_deref())
            .and_then(|source| source.strip_prefix("operator:ask#"))
            .and_then(|number| number.parse::<u64>().ok());
        let said = {
            let mut state = self.state();
            let Some(stated) = &state.open else {
                return;
            };
            let line =
                call.kind == Kind::Shell && stated.until.as_deref() == Some(call.subject.as_str());
            if line && home {
                // A command that ran to its end is `Ok` whatever it exited
                // with, and what it printed says nothing: its exit is what
                // the host saw it do.
                let exit = outcome.and_then(exit);
                let ok = exit == Some(0) && outcome.is_some_and(|done| done.status == Status::Ok);
                state.witness = Witness {
                    ran: Some((record, exit, ok)),
                    ..Witness::default()
                };
            } else {
                state.witness.came(record);
                if line {
                    state.witness.elsewhere = Some(record);
                }
            }
            claims(call) && request.is_some() && request == state.yes.take()
        };
        if said && let Some(ended) = self.end(How::Said) {
            self.keep(ended);
        }
    }

    /// A child's call returned: what passed before it says nothing now.
    pub fn child_returned(&self, record: u64) {
        self.state().witness.came(record);
    }

    /// The main agent wants to end its turn. A command that passed as its
    /// last call ends the goal here; else what is owed.
    pub fn at_stop(&self) -> Option<Owed> {
        let (stated, witness) = {
            let state = self.state();
            (state.open.clone()?, state.witness)
        };
        let why = match (&stated.until, witness.ran, witness.after) {
            (Some(_), Some((call, _, true)), None) => {
                if let Some(ended) = self.end(How::Passed(call)) {
                    self.keep(ended);
                }
                return None;
            }
            (None, ..) => {
                "it ended its turn and did not ask you whether the goal is reached".into()
            }
            (Some(command), None, _) => match witness.elsewhere {
                Some(call) => format!(
                    "{command} ran in another folder than the session's · #{call}: run it there"
                ),
                None => format!("{command} has not been run since the goal was set"),
            },
            (Some(command), Some((call, _, true)), Some(after)) => format!(
                "{command} passed in #{call}, but #{after} came after it: it has to be the last call"
            ),
            (Some(command), Some((call, exit, _)), _) => match exit {
                Some(exit) => format!("{command} ended with exit {exit} · #{call}"),
                None => format!("{command} did not pass · #{call}"),
            },
        };
        Some(Owed {
            words: stated.shown().to_owned(),
            why,
            ways: ways(&stated),
        })
    }

    /// The note every prompt carries while a goal is open.
    pub fn note(&self) -> Option<String> {
        let stated = self.open()?;
        Some(format!(
            "the operator's goal for this session: {}\nwhile it is open your turn does not end by \
             answering. {}",
            stated.shown(),
            ways(&stated)
        ))
    }
}

/// The exit code of the command a `run` ran; none when it did not exit.
fn exit(done: &Outcome) -> Option<i32> {
    done.did.iter().find_map(|did| match did {
        Did::Exit(code) => *code,
        _ => None,
    })
}

/// What the model is told it can do.
fn ways(stated: &Stated) -> String {
    let reached = match &stated.until {
        None => "if it is reached, call ask with \"goal\": true and say why in the question (the \
                 options you give are not shown)"
            .to_owned(),
        Some(command) => {
            format!(
                "it is reached when this exits 0 as your last call, run as it stands: {command}"
            )
        }
    };
    format!(
        "{reached}; to wait for an outside job, run the command that watches it; if you lack \
         something only the operator has, ask"
    )
}

#[cfg(test)]
mod tests;
