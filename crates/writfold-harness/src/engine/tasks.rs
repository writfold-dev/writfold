//! Background task roster and wake state inside the engine (#989, #950, #1604).
//! Every decision delegates to Core's proved [`writfold_core::native::task`].
mod presence;
mod wake;
pub use presence::goal_reason_words;

use super::Engine;
use crate::{
    event::{Command, SessionPresence, TaskConfig, TaskEvent, TaskView, View},
    id::AgentId,
};
use std::collections::BTreeMap;
use writfold_core::{
    guard::Fact,
    native::{
        authority::{By, Effect},
        goal::Ended as GoalEnded,
        receipt::Cover,
        task::{
            self, Event as CoreEvent, How, Kind, Last, Launch, Limits, MAIN, Place, Quiet, State,
            Task,
        },
    },
};

/// One tracked background task plus its presentation metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskEntry {
    pub task: Task,
    pub command: String,
    pub why: String,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    pub lines: u64,
    pub last_line: String,
}

/// Session-wide background task roster held by [`Engine`].
#[derive(Debug)]
pub(crate) struct TaskRoster {
    pub config: TaskConfig,
    pub entries: Vec<TaskEntry>,
    pub wakes: u32,
    pub last: Last,
    pub attended_turn: bool,
    pub session_live: bool,
    pub child_notes: BTreeMap<AgentId, Vec<String>>,
    /// How the main agent's last turn ended, for `native::goal::reason` (#1604).
    pub last_goal_end: GoalEnded,
    /// Operator pressed a key within the last 60s with a draft/list/screen open (#950).
    pub typing: bool,
    /// Last presence emitted via `View::Task(TaskView::Presence(..))`.
    pub last_presence: SessionPresence,
    /// Whether outside program messages may wake an idle main agent (#1840).
    pub outside_wakes: bool,
}

impl Default for TaskRoster {
    fn default() -> Self {
        TaskRoster {
            config: TaskConfig::default(),
            entries: Vec::new(),
            wakes: 0,
            last: Last::ByItself,
            attended_turn: true,
            session_live: true,
            child_notes: BTreeMap::new(),
            last_goal_end: GoalEnded::None,
            typing: false,
            last_presence: SessionPresence::default(),
            outside_wakes: false,
        }
    }
}

impl TaskRoster {
    fn tasks(&self) -> Vec<Task> {
        self.entries.iter().map(|e| e.task).collect()
    }

    pub(crate) fn quiet(&self, idle: bool) -> Quiet {
        Quiet {
            sitting: self.config.sitting,
            idle,
            last: self.last,
            wakes: self.wakes,
            limit: self.config.wakes,
            on: self.config.wake,
        }
    }
}

impl Engine {
    /// Current `[tasks]` configuration in force.
    pub fn task_config(&self) -> TaskConfig {
        self.tasks.config
    }

    /// Snapshot of all tasks in this session.
    pub fn task_entries(&self) -> &[TaskEntry] {
        &self.tasks.entries
    }

    /// Counted wakes used since the operator's last prompt.
    pub fn task_wakes_used(&self) -> u32 {
        self.tasks.wakes
    }

    /// Whether the current main turn began from an operator prompt (attended).
    pub fn task_turn_attended(&self) -> bool {
        self.tasks.attended_turn
    }

    /// How the main agent's last turn ended (for `native::goal::reason`, #1604).
    pub fn last_goal_end(&self) -> GoalEnded {
        self.tasks.last_goal_end
    }

    /// Ask `native::task::start` whether `owner` may start a background task (#989).
    pub fn task_start_check(
        &self,
        owner: AgentId,
        held: &[Effect],
        free_by: Option<By>,
        contained: Fact,
        ignored: &[u64],
    ) -> Launch {
        let roster = self.tasks.tasks();
        let owner_live = self.agents.get(&owner).is_some_and(|state| !state.finished);
        let place = Place {
            owner: u64::from(owner.0),
            owner_live,
            session_live: self.tasks.session_live,
            limits: Limits {
                session: self.tasks.config.session,
                agent: self.tasks.config.agent,
            },
        };
        task::start(held, free_by, contained, ignored, &roster, place)
    }

    /// Ask `native::task::may` whether `actor` may read, wait for, or stop `id`.
    pub fn task_may(&self, actor: AgentId, id: u64) -> bool {
        let Some(entry) = self.tasks.entries.iter().find(|e| e.task.id == id) else {
            return false;
        };
        let mut above = Vec::new();
        let mut cur = AgentId(u32::try_from(entry.task.owner).unwrap_or(0));
        while let Some(parent) = self.agents.get(&cur).and_then(|s| s.parent).map(|(p, _)| p) {
            above.push(u64::from(parent.0));
            cur = parent;
        }
        task::may(u64::from(actor.0), entry.task.owner, &above)
    }

    /// Ask `native::task::takes` whether task `id` is still running.
    pub fn task_takes(&self, id: u64) -> bool {
        self.tasks
            .entries
            .iter()
            .find(|e| e.task.id == id)
            .is_some_and(|e| task::takes(e.task))
    }

    /// Ask `native::task::cover` for the receipt coverage of `read task:<id>`.
    pub fn task_cover(&self, id: u64, run: Cover) -> Cover {
        match self.tasks.entries.iter().find(|e| e.task.id == id) {
            Some(entry) => task::cover(entry.task, run),
            None => Cover::Unknown,
        }
    }

    /// Whether a marked task of the main agent is currently running (#950, #1604).
    pub fn has_running_marked_task(&self) -> bool {
        self.tasks
            .entries
            .iter()
            .any(|e| e.task.owner == MAIN && e.task.marked && task::takes(e.task))
    }

    /// Whether any task of the main agent has an untold end (#950).
    pub fn has_untold_task_end(&self) -> bool {
        self.tasks.entries.iter().any(|e| task::due(e.task, MAIN))
    }

    /// Exact single-source predicate for `#950` / `#1604`: if any currently
    /// running marked task of the main agent ended right now, would it wake
    /// the main agent? Asks `native::task::wakes` and `native::goal::wake`
    /// directly without duplicating any rule.
    pub fn waiting_can_wake(&self) -> bool {
        let quiet = self.tasks.quiet(true);
        self.tasks.entries.iter().any(|e| {
            if e.task.owner != MAIN || !e.task.marked || !task::takes(e.task) {
                return false;
            }
            let ended = task::apply(
                e.task,
                CoreEvent::Exit {
                    id: e.task.id,
                    code: 0,
                    whole: true,
                },
            );
            let task_wakes = task::wakes(ended, quiet);
            self.goal_wake(task_wakes)
        })
    }

    /// Apply one [`TaskEvent`] to the engine roster.
    pub(super) fn apply_task(&mut self, ev: TaskEvent, out: &mut Vec<Command>) {
        match ev {
            TaskEvent::Configure(cfg) => self.tasks.config = cfg,
            TaskEvent::Start {
                id,
                owner,
                command,
                why,
                marked,
                attended,
                started_ms,
            } => self.start_task(
                (id, owner, marked, attended, started_ms),
                (command, why),
                out,
            ),
            TaskEvent::Output {
                id,
                lines,
                last_line,
            } => {
                if let Some(entry) = self.tasks.entries.iter_mut().find(|e| e.task.id == id)
                    && task::takes(entry.task)
                {
                    entry.lines = lines;
                    entry.last_line = last_line.clone();
                    out.push(Command::Show(View::Task(TaskView::Output {
                        id,
                        lines,
                        last_line,
                    })));
                }
            }
            TaskEvent::End { id, how, ended_ms } => self.end_task(id, how, ended_ms, out),
            TaskEvent::Stop { id, by } => {
                let now = self.now_ms();
                self.transition_task(id, CoreEvent::Stop { id, by }, Some(now), true, out);
            }
            TaskEvent::Clock { id, ran, limit } => {
                let now = self.now_ms();
                self.transition_task(
                    id,
                    CoreEvent::Clock { id, ran, limit },
                    Some(now),
                    true,
                    out,
                );
            }
            TaskEvent::NotStarted { id } => {
                let now = self.now_ms();
                self.transition_task(id, CoreEvent::NotStarted { id }, Some(now), false, out);
            }
            TaskEvent::Noted { id, reader } => {
                if let Some(entry) = self.tasks.entries.iter_mut().find(|e| e.task.id == id) {
                    entry.task = task::noted(entry.task, u64::from(reader.0));
                }
            }
            TaskEvent::Wake => self.try_wake_tasks(out),
            TaskEvent::Typing(active) => {
                self.tasks.typing = active;
                if !active {
                    self.try_wake_tasks(out);
                    super::lifecycle::wake::try_wake_handed_over(self, out);
                }
            }
            TaskEvent::OutsideWakes(enabled) => {
                self.tasks.outside_wakes = enabled;
            }
        }
    }

    fn start_task(
        &mut self,
        (id, owner, marked, attended, started_ms): (u64, AgentId, bool, bool, u64),
        (command, why): (String, String),
        out: &mut Vec<Command>,
    ) {
        if self.tasks.entries.iter().any(|e| e.task.id == id) {
            return;
        }
        self.tasks.entries.push(TaskEntry {
            task: Task {
                id,
                owner: u64::from(owner.0),
                kind: Kind::Task,
                state: State::Running,
                told: false,
                marked,
                attended,
            },
            command: command.clone(),
            why: why.clone(),
            started_ms,
            ended_ms: None,
            lines: 0,
            last_line: String::new(),
        });
        out.push(Command::Show(View::Task(TaskView::Started {
            id,
            owner,
            command,
            why,
            marked,
            started_ms,
        })));
    }

    fn end_task(&mut self, id: u64, how: How, ended_ms: u64, out: &mut Vec<Command>) {
        let core_ev = match how {
            How::Exit { code, whole } => CoreEvent::Exit { id, code, whole },
            How::Stopped(by) => CoreEvent::Stop { id, by },
            How::OwnerEnded => CoreEvent::OwnerEnded(
                self.tasks
                    .entries
                    .iter()
                    .find(|e| e.task.id == id)
                    .map_or(MAIN, |e| e.task.owner),
            ),
            How::SessionEnded => CoreEvent::SessionEnded,
            How::Limit => CoreEvent::Clock {
                id,
                ran: 1,
                limit: 1,
            },
            How::Lost | How::NotStarted => CoreEvent::NotStarted { id },
        };
        self.transition_task(id, core_ev, Some(ended_ms), false, out);
    }

    fn transition_task(
        &mut self,
        id: u64,
        core_ev: CoreEvent,
        ended_ms: Option<u64>,
        emit_stop: bool,
        out: &mut Vec<Command>,
    ) {
        let mut changed = None;
        if let Some(entry) = self.tasks.entries.iter_mut().find(|e| e.task.id == id) {
            let before = entry.task.state;
            let after = task::apply(entry.task, core_ev);
            if before != after.state {
                entry.task = after;
                entry.ended_ms = ended_ms;
                if let State::Ended(how) = after.state {
                    changed = Some(how);
                }
            }
        }
        if let Some(how) = changed {
            if emit_stop {
                out.push(Command::StopTask { id });
            }
            out.push(Command::Show(View::Task(TaskView::Ended {
                id,
                how,
                ended_ms: ended_ms.unwrap_or_else(|| self.now_ms()),
            })));
            self.try_wake_tasks(out);
        }
    }
}

#[cfg(test)]
mod presence_tests;
#[cfg(test)]
mod tests;
