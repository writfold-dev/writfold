//! The host's side of background tasks (#989): the processes, what each
//! agent has read of them, and what a call about one answers. It decides
//! nothing: whether a command is left running, whose task is whose and how
//! one ends are the engine's, from `native::task`.
use super::super::failed;
use super::leave::{Left, PATIENCE};
use super::stops::Stops;
use super::{args, barred, folders, needs_why, sandbox};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use writfold_core::native::grants::Grants;
use writfold_core::native::task::{How, Refusal};
use writfold_harness::event::{Bounds, TaskFact, TaskOrder, Why};
use writfold_harness::id::{AgentId, CallId};
use writfold_harness::standings::lasting;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

mod said;

/// Whether the model is offered background tasks. Off until the box that
/// asks about one says that it lasts: nobody may start a lasting call from
/// a box that does not say so (#989, step 4).
pub(crate) const LASTING: bool = false;

/// A `wait` that names no time.
const WAIT: u64 = 60;
/// The longest one `wait` waits.
const MOST_WAIT: u64 = 600;
/// How often a wait looks.
const LOOK: Duration = Duration::from_millis(20);

/// What a call about a task is answered from, as the engine said it.
enum Answer {
    Started {
        id: u64,
        writable: Vec<String>,
        network: bool,
    },
    Show {
        id: u64,
        ended: Option<How>,
        unstarted: Option<String>,
    },
    Refused(Why),
    NotStarted(String),
}

/// One task's process.
struct Process {
    /// Gone once its exit was taken or it was killed.
    left: Left,
    /// Its exit status and whether all its output was read.
    exit: Option<(i32, bool)>,
    life_s: u64,
    /// Its age was reported.
    expired: bool,
    /// The bytes each agent has read.
    read: BTreeMap<AgentId, usize>,
}

#[derive(Default)]
struct State {
    processes: BTreeMap<u64, Process>,
    /// The calls the engine was asked about and has not run.
    asking: BTreeMap<CallId, Call>,
    answers: BTreeMap<CallId, Answer>,
    facts: Vec<TaskFact>,
}

/// Where a task's command runs.
pub struct Place {
    pub tree: PathBuf,
    pub trees: crate::trees::Trees,
    pub kb: PathBuf,
    pub roots: crate::roots::Shared,
    pub session: String,
    pub held: Grants,
    pub stops: Arc<Stops>,
}

/// The session's tasks as processes. Dropping it kills every one.
pub struct Host {
    pub at: Place,
    /// [`LASTING`].
    pub on: bool,
    state: Mutex<State>,
}

fn note(text: String, status: Status, coverage: Coverage, source: Option<String>) -> Outcome {
    Outcome {
        did: Vec::new(),
        status,
        text,
        receipt: Receipt {
            record: None,
            source,
            coverage,
            lines: None,
        },
    }
}

/// The folders at the top of `tree` that Git ignores whole and that exist.
fn ignored(tree: &std::path::Path, kb: &std::path::Path) -> Vec<String> {
    let all = crate::tools::ignored::folders(tree, kb).unwrap_or_default();
    all.iter()
        .filter(|folder| folder.components().count() == 1)
        .filter(|folder| {
            tree.join(folder)
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir())
        })
        .filter_map(|folder| folder.to_str().map(str::to_owned))
        .collect()
}

impl Host {
    pub fn new(at: Place, on: bool) -> Self {
        Self {
            at,
            on,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The fact a call about a task puts to the engine, `None` for any
    /// other call.
    pub fn fact(&self, call: &Call) -> Option<Result<TaskFact, String>> {
        if !self.on {
            return None;
        }
        let fact = if call.tool == "run" && lasting(call) {
            self.start_fact(call)
        } else if call.tool == "task" {
            said::asked(&call.subject, &call.args).map(|(id, stop)| TaskFact::Ask {
                call: call.id,
                id,
                stop,
            })
        } else if call.tool == "read" && call.subject.starts_with("task:") {
            said::number(&call.subject).map(|id| TaskFact::Ask {
                call: call.id,
                id,
                stop: false,
            })
        } else {
            return None;
        };
        if fact.is_ok() {
            self.state().asking.insert(call.id, call.clone());
        }
        Some(fact)
    }

    fn start_fact(&self, call: &Call) -> Result<TaskFact, String> {
        let want = args::parse(&call.args)?;
        if needs_why(&want, self.at.held) && want.why.is_none() {
            return Err("error: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        let tree = self.at.trees.root(call.agent, &self.at.tree)?;
        let kb = self.at.trees.kb_for(call.agent, &self.at.tree, &self.at.kb);
        let ignored = if want.write {
            ignored(&tree, &kb)
        } else {
            Vec::new()
        };
        Ok(TaskFact::Start {
            call: call.id,
            contained: sandbox::available(),
            ignored,
            bounds: Bounds::default(),
        })
    }

    /// Carry out what the engine decided.
    pub fn order(&self, order: &TaskOrder) -> Result<(), String> {
        match order {
            TaskOrder::Start {
                call,
                id,
                command,
                writable,
                network,
            } => {
                let started = self.start(*call, *id, (command, writable, *network));
                let answer = match &started {
                    Ok(()) => Answer::Started {
                        id: *id,
                        writable: writable.clone(),
                        network: *network,
                    },
                    Err(why) => Answer::NotStarted(why.clone()),
                };
                self.state().answers.insert(*call, answer);
                started
            }
            TaskOrder::Show {
                call,
                id,
                ended,
                unstarted,
            } => {
                let answer = Answer::Show {
                    id: *id,
                    ended: *ended,
                    unstarted: unstarted.clone(),
                };
                self.state().answers.insert(*call, answer);
                Ok(())
            }
            TaskOrder::Refused { call, why } => {
                self.state().answers.insert(*call, Answer::Refused(*why));
                Ok(())
            }
            TaskOrder::Kill { id } => {
                if let Some(process) = self.state().processes.get_mut(id) {
                    process.left.stop();
                }
                Ok(())
            }
        }
    }

    fn start(
        &self,
        call: CallId,
        id: u64,
        (line, writable, network): (&str, &[String], bool),
    ) -> Result<(), String> {
        let asking = self.state().asking.get(&call).cloned();
        let call = asking.ok_or("the call that asked for it is gone")?;
        let want = args::parse(&call.args)?;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut more = folders::resolved(&want, home.as_deref())?;
        folders::as_judged(&call, &more)?;
        let root = self.at.trees.root(call.agent, &self.at.tree)?;
        let kb = self.at.trees.kb_for(call.agent, &self.at.tree, &self.at.kb);
        let (Ok(tree), Ok(kb)) = (std::fs::canonicalize(root), std::fs::canonicalize(kb)) else {
            return Err("the work tree or the KB cannot be resolved".into());
        };
        // The engine refused a named folder to write: what is left are the
        // ignored folders it named.
        more.write = writable.iter().map(|folder| tree.join(folder)).collect();
        let words = writfold_harness::argv::words(line);
        let program = sandbox::Program::of(line, words.as_deref());
        let roots = self.at.roots.now();
        if let Some(name) = program.missing(&roots) {
            return Err(barred::missing(call.id, name, &self.at.roots));
        }
        let session = &self.at.session;
        let command = sandbox::command(
            &tree,
            &kb,
            program,
            (false, network),
            (&more, &roots),
            session,
        );
        let left = Left::start(&command).map_err(|why| why.to_string())?;
        let process = Process {
            left,
            exit: None,
            life_s: Bounds::default().life_s,
            expired: false,
            read: BTreeMap::new(),
        };
        self.state().processes.insert(id, process);
        Ok(())
    }

    /// What happened to the tasks since the last time.
    pub fn facts(&self) -> Vec<TaskFact> {
        let mut state = self.state();
        let state = &mut *state;
        for (&id, process) in &mut state.processes {
            if let Some(exit) = process.left.poll(PATIENCE) {
                process.exit = Some((exit.code, exit.whole));
                state.facts.push(TaskFact::Exited {
                    id,
                    code: exit.code,
                    whole: exit.whole,
                });
            }
            let ran_s = process.left.age().as_secs();
            if process.exit.is_none() && !process.expired && ran_s >= process.life_s {
                process.expired = true;
                state.facts.push(TaskFact::Clock { id, ran_s });
            }
        }
        std::mem::take(&mut state.facts)
    }

    /// Wait until task `id` ends or writes a line, `seconds` pass, or the
    /// operator stops the call.
    fn wait(&self, call: &Call, id: u64, seconds: u64) {
        let stop = self.at.stops.flag(call.id, call.agent);
        let until = Instant::now() + Duration::from_secs(seconds.min(MOST_WAIT));
        let mut lines = None;
        while Instant::now() < until && !stop.load(std::sync::atomic::Ordering::SeqCst) {
            {
                let mut state = self.state();
                let state = &mut *state;
                let Some(process) = state.processes.get_mut(&id) else {
                    break;
                };
                if let Some(exit) = process.left.poll(PATIENCE) {
                    process.exit = Some((exit.code, exit.whole));
                    state.facts.push(TaskFact::Exited {
                        id,
                        code: exit.code,
                        whole: exit.whole,
                    });
                }
                let now = process.left.log().lines;
                let wrote = *lines.get_or_insert(now) != now;
                if wrote || process.exit.is_some() {
                    break;
                }
            }
            std::thread::sleep(LOOK);
        }
        self.at.stops.done(call.id);
    }
}

impl Tool for Host {
    fn name(&self) -> &'static str {
        "task"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn cancel(&self, call: &Call) {
        self.at.stops.stop(call.id);
    }

    /// The result of a call the engine has answered.
    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let answer = {
            let mut state = self.state();
            state.asking.remove(&call.id);
            state.answers.remove(&call.id)
        };
        match answer {
            None => failed("error: the harness has no answer for this call".into()),
            Some(Answer::Refused(why)) => failed(refused(why)),
            Some(Answer::NotStarted(why)) => failed(format!("not started: {why}")),
            Some(Answer::Started {
                id,
                writable,
                network,
            }) => note(
                said::started(id, &call.subject, &writable, network),
                Status::Ok,
                Coverage::Unknown,
                None,
            ),
            Some(Answer::Show {
                id,
                ended,
                unstarted,
            }) => self.shown(call, id, (ended, unstarted)),
        }
    }
}

fn refused(why: Why) -> String {
    match why {
        Why::NoSuchTask => "error: there is no task of that number".into(),
        Why::NotYours => "error: that task is not yours: an agent reads and stops its own tasks and its descendants'".into(),
        Why::Start(why) => match why {
            Refusal::Run(barred) => barred::said(barred),
            Refusal::Outside => "not started: a task never leaves the sandbox\nnext: run it in the foreground".into(),
            Refusal::Writes => "not started: a task writes only folders Git ignores, and this call names one to write\nnext: run it in the foreground".into(),
            Refusal::OwnerEnded | Refusal::SessionEnded => "not started: no task starts in a session or an agent that has ended".into(),
            Refusal::SessionFull | Refusal::AgentFull => "not started: the most tasks that run at once are running\nnext: stop one with `task`, or wait for one to end".into(),
            Refusal::NoNumber => "not started: there is no task number left".into(),
        },
    }
}

#[cfg(test)]
mod tests;
