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
use writfold_core::native::task::{How, Limits};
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
    command: String,
    /// Gone once its exit was taken or it was killed.
    left: Left,
    /// Its exit status and whether all its output was read.
    exit: Option<(i32, bool)>,
    life_s: u64,
    /// Its age was reported.
    expired: bool,
    /// The bytes and whole lines each agent has read.
    read: BTreeMap<AgentId, (usize, u64)>,
}

#[derive(Default)]
struct State {
    processes: BTreeMap<u64, Process>,
    /// The calls the engine was asked about and has not run.
    asking: BTreeMap<CallId, Call>,
    answers: BTreeMap<CallId, Answer>,
    facts: Vec<TaskFact>,
    /// The session's `[tasks]`, for the next start.
    bounds: Bounds,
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

impl Process {
    /// Its exit, the first time it is seen.
    fn exited(&mut self, id: u64) -> Option<TaskFact> {
        let exit = self.left.poll(PATIENCE)?;
        self.exit = Some((exit.code, exit.whole));
        Some(TaskFact::Exited {
            id,
            code: exit.code,
            whole: exit.whole,
            ran_s: self.left.age().as_secs(),
            lines: self.left.log().lines,
        })
    }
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

    /// Take the session's `[tasks]` for the starts that follow.
    pub fn bound(&self, tasks: &writfold_harness::standings::Tasks) {
        self.state().bounds = Bounds {
            limits: Limits {
                session: tasks.session,
                agent: tasks.agent,
            },
            life_s: tasks.hours.saturating_mul(3600),
        };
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

    /// What the box about a lasting call names, before it is judged: the
    /// ignored folders it would write and how long it may run.
    pub fn foreseen(&self, call: &Call) -> Option<TaskFact> {
        if !(self.on && call.tool == "run" && lasting(call)) {
            return None;
        }
        let want = args::parse(&call.args).ok()?;
        Some(TaskFact::Foreseen {
            call: call.id,
            writable: self.writable(call, want.write).ok()?,
            life_s: self.state().bounds.life_s,
        })
    }

    /// The ignored folders a task of `call`'s agent may write.
    fn writable(&self, call: &Call, write: bool) -> Result<Vec<String>, String> {
        if !write {
            return Ok(Vec::new());
        }
        let tree = self.at.trees.root(call.agent, &self.at.tree)?;
        let kb = self.at.trees.kb_for(call.agent, &self.at.tree, &self.at.kb);
        Ok(ignored(&tree, &kb))
    }

    fn start_fact(&self, call: &Call) -> Result<TaskFact, String> {
        let want = args::parse(&call.args)?;
        if needs_why(&want, self.at.held) && want.why.is_none() {
            return Err("error: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        let ignored = self.writable(call, want.write)?;
        Ok(TaskFact::Start {
            call: call.id,
            contained: sandbox::available(),
            ignored,
            bounds: self.state().bounds,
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
        let mut state = self.state();
        let process = Process {
            command: line.to_owned(),
            left,
            exit: None,
            life_s: state.bounds.life_s,
            expired: false,
            read: BTreeMap::new(),
        };
        state.processes.insert(id, process);
        Ok(())
    }

    /// What happened to the tasks since the last time.
    pub fn facts(&self) -> Vec<TaskFact> {
        let mut state = self.state();
        let state = &mut *state;
        for (&id, process) in &mut state.processes {
            state.facts.extend(process.exited(id));
            let ran_s = process.left.age().as_secs();
            if process.exit.is_none() && !process.expired && ran_s >= process.life_s {
                process.expired = true;
                state.facts.push(TaskFact::Clock { id, ran_s });
            }
        }
        std::mem::take(&mut state.facts)
    }

    /// What a row says of task `id`'s process: how long it has run, the
    /// lines it wrote and the last of them.
    pub fn seen(&self, id: u64) -> Option<(u64, u64, String)> {
        let state = self.state();
        let process = state.processes.get(&id)?;
        let log = process.left.log();
        Some((process.left.age().as_secs(), log.lines, log.last_line()))
    }

    /// How many bytes task `id` has written, for a screen that follows it.
    pub fn written(&self, id: u64) -> Option<usize> {
        let state = self.state();
        let process = state.processes.get(&id)?;
        let total = process.left.log().drained.total;
        Some(total)
    }

    /// What task `id` wrote, as the harness keeps it: its start and its end,
    /// with what is between them counted.
    pub fn output(&self, id: u64) -> Option<String> {
        let state = self.state();
        let process = state.processes.get(&id)?;
        let shown = process.left.log().drained.shown().0;
        Some(shown)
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
                state.facts.extend(process.exited(id));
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
            Some(Answer::Refused(why)) => failed(self.refused(why)),
            Some(Answer::NotStarted(why)) => failed(format!("not started: {why}")),
            Some(Answer::Started {
                id,
                writable,
                network,
            }) => note(
                said::started(id, &call.subject, &writable, network),
                Status::Ok,
                Coverage::Unknown,
                Some(said::named(id, None)),
            ),
            Some(Answer::Show {
                id,
                ended,
                unstarted,
            }) => self.shown(call, id, (ended, unstarted)),
        }
    }
}

#[cfg(test)]
mod tests;
