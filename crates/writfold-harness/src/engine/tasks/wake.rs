//! Background task lifecycle hooks and wake decisions (#989, #950, #1604).
use super::TaskEntry;
use crate::{
    engine::Engine,
    event::{Command, Released, TaskView, View, how_words},
    id::AgentId,
    turn::{Ended, Input, Phase},
};
use writfold_core::native::{
    goal::Ended as GoalEnded,
    task::{self, Event as CoreEvent, How, Last, MAIN, State},
};

impl Engine {
    /// Operator submitted a prompt to `MAIN`: reset counted wake counter via
    /// `native::task::counted`, mark turn attended, and reset `last`.
    pub(in crate::engine) fn tasks_on_operator_prompt(&mut self) {
        self.tasks.wakes = task::counted(self.tasks.wakes, true, false);
        self.tasks.attended_turn = true;
        self.tasks.last = Last::ByItself;
        self.tasks.last_goal_end = GoalEnded::None;
    }

    /// Record how the main agent's turn ended, for task wakes and `goal::reason`.
    pub(in crate::engine) fn tasks_on_main_ended(&mut self, how: Ended, spent: bool, broke: bool) {
        self.tasks.last = match how {
            Ended::Settled | Ended::Unsettled => Last::ByItself,
            Ended::Interrupted if broke || spent => Last::Failed,
            Ended::Interrupted => Last::Stopped,
            Ended::Declined | Ended::Held => Last::Failed,
        };
        self.tasks.last_goal_end = match how {
            Ended::Settled => GoalEnded::Settled,
            Ended::Unsettled => GoalEnded::Unsettled,
            Ended::Declined => GoalEnded::Declined,
            Ended::Held => GoalEnded::Withheld,
            Ended::Interrupted if spent => GoalEnded::Spent,
            Ended::Interrupted if broke => GoalEnded::Failed,
            Ended::Interrupted => GoalEnded::Interrupted,
        };
    }

    /// End every task owned by a finishing child (`OwnerEnded`) and remember
    /// notes for its parent's spawn result (#989).
    pub(in crate::engine) fn tasks_on_owner_ended(
        &mut self,
        owner: AgentId,
        out: &mut Vec<Command>,
    ) {
        if owner == AgentId::MAIN {
            return;
        }
        let owner_u64 = u64::from(owner.0);
        let now = self.now_ms();
        let mut notes = Vec::new();
        for entry in &mut self.tasks.entries {
            let before = entry.task.state;
            let after = task::apply(entry.task, CoreEvent::OwnerEnded(owner_u64));
            if before != after.state {
                entry.task = after;
                entry.ended_ms = Some(now);
                out.push(Command::StopTask { id: entry.task.id });
                out.push(Command::Show(View::Task(TaskView::Ended {
                    id: entry.task.id,
                    how: How::OwnerEnded,
                    ended_ms: now,
                })));
                notes.push(format!(
                    "background task {} ended with child (`{}`)",
                    entry.task.id, entry.command
                ));
            }
            if task::due(entry.task, owner_u64) {
                entry.task = task::noted(entry.task, owner_u64);
            }
        }
        if !notes.is_empty() {
            self.tasks
                .child_notes
                .entry(owner)
                .or_default()
                .extend(notes);
        }
    }

    /// Notes about child tasks stopped when `owner` ended, for `report_end`.
    pub(in crate::engine) fn take_child_task_notes(&mut self, owner: AgentId) -> Vec<String> {
        self.tasks.child_notes.remove(&owner).unwrap_or_default()
    }

    /// End every running task when the session ends (`SessionEnded`).
    pub(in crate::engine) fn tasks_on_session_ended(&mut self, out: &mut Vec<Command>) {
        self.tasks.session_live = false;
        let now = self.now_ms();
        for entry in &mut self.tasks.entries {
            let before = entry.task.state;
            let after = task::apply(entry.task, CoreEvent::SessionEnded);
            if before != after.state {
                entry.task = after;
                entry.ended_ms = Some(now);
                out.push(Command::StopTask { id: entry.task.id });
                out.push(Command::Show(View::Task(TaskView::Ended {
                    id: entry.task.id,
                    how: How::SessionEnded,
                    ended_ms: now,
                })));
            }
        }
    }

    /// Mark any running task `Lost` on resume and hand orphaned ends to `MAIN`
    /// via `native::task::resumed` (#989).
    pub(in crate::engine) fn tasks_on_resume(&mut self) {
        self.tasks.last_goal_end = GoalEnded::None;
        for entry in &mut self.tasks.entries {
            let owner = AgentId(u32::try_from(entry.task.owner).unwrap_or(0));
            let owner_live = self.agents.get(&owner).is_some_and(|state| !state.finished);
            entry.task = task::resumed(entry.task, owner_live);
        }
    }

    /// Collect and mark every untold ended task owned by `reader` via
    /// `native::task::{due, noted}`.
    pub(in crate::engine) fn take_due_task_notes(&mut self, reader: AgentId) -> Vec<String> {
        let r = u64::from(reader.0);
        let mut notes = Vec::new();
        for entry in &mut self.tasks.entries {
            if task::due(entry.task, r) {
                entry.task = task::noted(entry.task, r);
                notes.push(format_end_note(entry));
            }
        }
        notes
    }

    /// Check whether any ended marked task of `MAIN` wakes the main agent via
    /// `native::task::{wakes, counts_wake, counted}` and `native::goal::wake`.
    pub(in crate::engine) fn try_wake_tasks(&mut self, out: &mut Vec<Command>) {
        let idle = self.phase(AgentId::MAIN) == Some(Phase::Idle)
            && self.free()
            && self.waiting.is_empty();
        if !idle || self.tasks.typing {
            return;
        }
        let quiet = self.tasks.quiet(true);
        let waking_ids: Vec<(u64, bool)> = self
            .tasks
            .entries
            .iter()
            .filter_map(|e| {
                let tw = task::wakes(e.task, quiet);
                self.goal_wake(tw)
                    .then_some((e.task.id, task::counts_wake(e.task)))
            })
            .collect();
        if waking_ids.is_empty() {
            let limit_blocked = self.tasks.entries.iter().any(|e| {
                e.task.marked
                    && !e.task.attended
                    && task::due(e.task, MAIN)
                    && self.tasks.wakes >= self.tasks.config.wakes
                    && self.tasks.config.wakes > 0
            });
            if limit_blocked {
                out.push(Command::Show(View::Task(TaskView::Held {
                    wakes: self.tasks.wakes,
                    limit: self.tasks.config.wakes,
                })));
            }
            return;
        }
        let any_unattended = waking_ids.iter().any(|(_, counts)| *counts);
        let under_goal = self.goal_granted().is_some();
        let next_wakes = if under_goal {
            self.tasks.wakes
        } else {
            task::counted(self.tasks.wakes, false, any_unattended)
        };
        let wake_num = (!under_goal && any_unattended).then_some(next_wakes);
        self.tasks.wakes = next_wakes;
        self.tasks.attended_turn = false;
        let notes = self.take_due_task_notes(AgentId::MAIN);
        let combined = notes.join("\n");
        out.push(Command::Show(View::Task(TaskView::Woken {
            note: combined.clone(),
            wake_num,
            wake_limit: self.tasks.config.wakes,
        })));
        if let Some(state) = self.agents.get_mut(&AgentId::MAIN) {
            state.released.push(Released::Note {
                source: "task".to_owned(),
                text: combined,
            });
        }
        crate::engine::allowance::renew_wake(self);
        let wait = self.fresh();
        self.advance(AgentId::MAIN, Input::Prompt(wait), out);
    }
}

fn format_end_note(entry: &TaskEntry) -> String {
    let how = match entry.task.state {
        State::Ended(how) => how_words(how),
        State::Running => "running".to_owned(),
    };
    let why = if entry.why.is_empty() {
        String::new()
    } else {
        format!(" ({})", entry.why)
    };
    format!(
        "task {} ended: {} — `{}`{why} · read task:{} for output",
        entry.task.id, how, entry.command, entry.task.id
    )
}
