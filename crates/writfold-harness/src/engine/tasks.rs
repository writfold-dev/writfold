//! The session's background tasks (#989): the roster, and each fact applied
//! to it through `native::task`, which decides. Nothing here does.
use super::Engine;
use crate::detail::Lasting;
use crate::event::{Bounds, Command, TaskFact, TaskOrder, View, Why};
use crate::id::{AgentId, CallId};
use crate::standings::{self, Reach as Rung, flag, listed};
use crate::tool::Call;
use std::collections::BTreeMap;
use writfold_core::guard::Fact;
use writfold_core::native::approval::Folder;
use writfold_core::native::grants::{Effect, Grants};
use writfold_core::native::run::{Approved, Reach, Worker};
use writfold_core::native::stopped;
use writfold_core::native::task::{self, Asked, Place, Start, Stopper};

/// What the call asks to reach, as its box reads its arguments.
fn reach(call: &Call) -> Reach {
    Reach {
        write: flag(&call.args, "write"),
        network: flag(&call.args, "network"),
        folders: listed(&call.args, "read") || listed(&call.args, "write"),
        outside: flag(&call.args, "outside"),
    }
}

/// What was approved of a call that runs, rung by rung: the rungs its box
/// named, and nothing when none of them had to be cleared.
fn approved(call: &Call) -> Approved {
    let cleared = standings::above_standing(call);
    let rungs = standings::reaches(call);
    let named = |rung: Rung| cleared && rungs.contains(&rung);
    Approved {
        write: named(Rung::Change),
        network: named(Rung::Network),
        folders: named(Rung::Folders),
        outside: named(Rung::Outside),
    }
}

/// An agent never granted a write is a read-only worker.
fn worker(grants: Grants) -> Worker {
    if grants.write {
        Worker::Writer
    } else {
        Worker::ReadOnly
    }
}

/// The folders the call names, each with what the host found of it.
fn named(call: &Call) -> Vec<Folder> {
    let folder = super::approvals::folders::folder;
    call.shows.iter().map(folder).collect()
}

/// One task of the session, running or ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Held {
    pub task: task::Task,
    /// The call that started it, and its command line.
    pub call: CallId,
    pub command: String,
    /// The ignored folders it may write.
    pub writable: Vec<String>,
    pub network: bool,
    /// Its life in seconds, as it was when it started.
    pub life_s: u64,
    /// Why it never ran.
    pub unstarted: Option<String>,
    /// How long it ran and the lines it wrote, when the host said.
    pub took: Option<(u64, u64)>,
    /// It was of an earlier sitting: nothing of its output is left.
    pub gone: bool,
}

/// The session's tasks, in the order they started.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Roster {
    held: Vec<Held>,
    /// The session ended and has not resumed: no task starts.
    over: bool,
    /// Calls whose result, once released, tells their agent of a task's end.
    tells: BTreeMap<CallId, u64>,
    /// Wakes since the operator's last prompt.
    wakes: u32,
    /// How the main agent's last turn ended; none when no turn of this
    /// sitting has.
    last: Option<task::Last>,
    /// A woken turn waits for its prompt site.
    waking: bool,
    /// A site refused a woken turn: nothing wakes until the operator speaks.
    barred: bool,
    /// What the host foresaw of calls that would leave a command running:
    /// the folders and the life in seconds.
    foreseen: BTreeMap<CallId, (Vec<String>, u64)>,
}

impl Roster {
    fn all(&self) -> Vec<task::Task> {
        self.held.iter().map(|held| held.task).collect()
    }
}

/// What a [`TaskFact::Start`] carries, besides its call.
struct Wants {
    contained: bool,
    ignored: Vec<String>,
    bounds: Bounds,
}

impl Engine {
    /// The session's tasks.
    pub fn tasks(&self) -> &[Held] {
        &self.tasks.held
    }

    pub(crate) fn task_fact(&mut self, fact: TaskFact, out: &mut Vec<Command>) {
        match fact {
            TaskFact::Foreseen {
                call,
                writable,
                life_s,
            } => {
                self.tasks.foreseen.insert(call, (writable, life_s));
            }
            TaskFact::Start {
                call,
                contained,
                ignored,
                bounds,
            } => {
                let wants = Wants {
                    contained,
                    ignored,
                    bounds,
                };
                self.task_start(call, wants, out);
            }
            TaskFact::Ask { call, id, stop } => self.task_ask(call, id, stop, out),
            TaskFact::Heard { call, id } => {
                if self.task_call(call).is_some() {
                    self.tasks.tells.insert(call, id);
                }
            }
            TaskFact::Exited {
                id,
                code,
                whole,
                ran_s,
                lines,
            } => {
                for held in &mut self.tasks.held {
                    if held.task.id == id && task::takes(held.task) {
                        held.took = Some((ran_s, lines));
                    }
                }
                self.task_event(task::Event::Exit { id, code, whole }, out);
            }
            TaskFact::Wake => self.task_wake(out),
            TaskFact::NotStarted { id, why } => self.task_unstarted(id, why, out),
            TaskFact::Stop { id } => {
                let by = Stopper::Operator;
                self.task_event(task::Event::Stop { id, by }, out);
            }
            TaskFact::Clock { id, ran_s } => {
                let Some(limit) = self.task(id).map(|held| held.life_s) else {
                    return;
                };
                let event = task::Event::Clock {
                    id,
                    ran: ran_s,
                    limit,
                };
                self.task_event(event, out);
            }
        }
    }

    /// What the box says of `call` when its command would keep running.
    pub(super) fn lasting_box(&self, call: &Call) -> Option<Lasting> {
        if !standings::lasting(call) {
            return None;
        }
        let seen = self.tasks.foreseen.get(&call.id);
        let writable = if flag(&call.args, "write") {
            seen.map(|(folders, _)| folders.clone())
        } else {
            Some(Vec::new())
        };
        let hours = seen.map_or(self.standings.tasks.hours, |(_, life_s)| life_s / 3600);
        Some(Lasting {
            writable,
            network: flag(&call.args, "network"),
            hours,
        })
    }

    fn task(&self, id: u64) -> Option<&Held> {
        self.tasks.held.iter().find(|held| held.task.id == id)
    }

    /// The running call with this number, and whose it is.
    fn task_call(&self, call: CallId) -> Option<(AgentId, &Call)> {
        let owner = self.owners.get(&call).copied()?;
        let (agent, pos) = self.running_at(owner, call)?;
        let held = self.agents.get(&agent)?.calls.get(pos)?;
        Some((agent, &held.call))
    }

    /// The running call `call` asks to leave its command running.
    fn task_start(&mut self, call: CallId, wants: Wants, out: &mut Vec<Command>) {
        if self.tasks.held.iter().any(|held| held.call == call) {
            return;
        }
        let Some((agent, asking)) = self.task_call(call) else {
            return;
        };
        let Some(state) = self.agents.get(&agent) else {
            return;
        };
        let command = asking.subject.clone();
        let asked = Asked {
            worker: worker(state.grants),
            held: self.held_for(agent, Effect::Write),
            contained: if wants.contained {
                Fact::Met
            } else {
                Fact::Unmet
            },
            reach: reach(asking),
            approved: approved(asking),
        };
        let named = named(asking);
        let ignored: Vec<u64> = (0..wants.ignored.len())
            .filter_map(|at| u64::try_from(at).ok())
            .collect();
        let place = Place {
            owner: u64::from(agent.0),
            owner_live: !state.finished,
            session_live: !self.tasks.over,
            limits: wants.bounds.limits,
        };
        let order = match task::start(asked, &named, &ignored, &self.tasks.all(), place) {
            Start::Refused(why) => TaskOrder::Refused {
                call,
                why: Why::Start(why),
            },
            Start::Started {
                id,
                writable,
                network,
            } => {
                let writable: Vec<String> = writable
                    .into_iter()
                    .filter_map(|at| wants.ignored.get(usize::try_from(at).ok()?).cloned())
                    .collect();
                self.tasks.held.push(Held {
                    task: task::Task {
                        id,
                        owner: place.owner,
                        state: task::State::Running,
                        told: false,
                    },
                    call,
                    command: command.clone(),
                    writable: writable.clone(),
                    network,
                    life_s: wants.bounds.life_s,
                    unstarted: None,
                    took: None,
                    gone: false,
                });
                TaskOrder::Start {
                    call,
                    id,
                    command,
                    writable,
                    network,
                }
            }
        };
        out.push(Command::Task(order));
    }

    /// The running call `call` asks to read task `id`, or to stop it.
    fn task_ask(&mut self, call: CallId, id: u64, stop: bool, out: &mut Vec<Command>) {
        let Some((agent, _)) = self.task_call(call) else {
            return;
        };
        let refused = match self.task(id).map(|held| held.task.owner) {
            None => Some(Why::NoSuchTask),
            Some(owner) if !self.may_touch(agent, owner) => Some(Why::NotYours),
            Some(_) => None,
        };
        if let Some(why) = refused {
            out.push(Command::Task(TaskOrder::Refused { call, why }));
            return;
        }
        if stop {
            let by = Stopper::Agent(u64::from(agent.0));
            self.task_event(task::Event::Stop { id, by }, out);
        }
        let Some(held) = self.task(id) else {
            return;
        };
        let ended = match held.task.state {
            task::State::Running => None,
            task::State::Ended(how) => Some(how),
        };
        let unstarted = held.unstarted.clone();
        out.push(Command::Task(TaskOrder::Show {
            call,
            id,
            ended,
            unstarted,
        }));
    }

    /// The host could not start task `id`: it ends as not started. The
    /// starting call tells it, once its result is released.
    fn task_unstarted(&mut self, id: u64, why: String, out: &mut Vec<Command>) {
        for held in &mut self.tasks.held {
            if held.task.id == id && task::takes(held.task) {
                held.unstarted = Some(why.clone());
                self.tasks.tells.insert(held.call, id);
            }
        }
        self.task_event(task::Event::NotStarted { id }, out);
    }

    /// `call`'s result was released to `agent`: an end it said is told.
    pub(super) fn task_released(&mut self, agent: AgentId, call: CallId) {
        self.tasks.foreseen.remove(&call);
        let Some(id) = self.tasks.tells.remove(&call) else {
            return;
        };
        let reader = u64::from(agent.0);
        for held in (self.tasks.held.iter_mut()).filter(|held| held.task.id == id) {
            held.task = task::noted(held.task, reader);
        }
    }

    /// Whether `actor` may read or stop a task of `owner`.
    fn may_touch(&self, actor: AgentId, owner: u64) -> bool {
        let parent = |agent: u64| {
            let id = AgentId(u32::try_from(agent).ok()?);
            let (parent, _) = self.agents.get(&id)?.parent?;
            Some(u64::from(parent.0))
        };
        let above: Vec<u64> = std::iter::successors(parent(owner), |&agent| parent(agent))
            .take(self.agents.len())
            .collect();
        task::may(u64::from(actor.0), owner, &above)
    }

    /// Apply `event` to every task. One that ends by it, other than by its
    /// own exit, is to be killed.
    fn task_event(&mut self, event: task::Event, out: &mut Vec<Command>) {
        let decided = !matches!(event, task::Event::Exit { .. });
        for held in &mut self.tasks.held {
            let running = task::takes(held.task);
            held.task = task::apply(held.task, event);
            if decided && running && !task::takes(held.task) {
                out.push(Command::Task(TaskOrder::Kill { id: held.task.id }));
            }
        }
    }

    /// A child ended: its tasks end with it.
    pub(super) fn end_tasks_of(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        if agent != AgentId::MAIN {
            self.task_event(task::Event::OwnerEnded(u64::from(agent.0)), out);
        }
    }

    /// The session closes: every task ends. A session that never had one
    /// keeps nothing of it, and its resume says nothing new.
    pub(super) fn end_tasks(&mut self, out: &mut Vec<Command>) {
        self.tasks.over = !self.tasks.held.is_empty();
        self.task_event(task::Event::SessionEnded, out);
    }

    /// The session resumes: what still ran is lost, and only the main agent
    /// goes on, so a child's untold ends are its.
    pub(super) fn resume_tasks(&mut self, out: &mut Vec<Command>) {
        self.tasks.over = false;
        for held in &mut self.tasks.held {
            let main = held.task.owner == u64::from(AgentId::MAIN.0);
            let ran = task::takes(held.task);
            held.task = task::resumed(held.task, main);
            held.gone = true;
            // A lost task that could write or reach the network is one of
            // the things nobody knows the end of (#972).
            let wrote = !held.writable.is_empty();
            if ran && stopped::uncertain(wrote, false, held.network) {
                out.push(Command::Show(View::Lost {
                    call: held.call,
                    head: format!("task {}: {}", held.task.id, held.command),
                }));
            }
        }
        // Nothing wakes before a turn of this sitting has ended.
        self.tasks.last = None;
    }

    /// Whether a resume has something to say of the tasks: one that had
    /// any starts again with none running and nothing that may wake.
    pub(crate) fn tasks_left_open(&self) -> bool {
        !self.tasks.held.is_empty()
    }
}

mod notes;
#[cfg(test)]
mod tests;
