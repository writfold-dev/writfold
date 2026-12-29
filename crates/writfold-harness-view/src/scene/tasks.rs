//! Background task rows and wake host rows in [`Scene`] (#950, #989).
use super::{BlockKind, Scene, block};
use crate::{decide::escape, drawn::drawn};
use writfold_harness::{
    event::{TaskHow as How, TaskView, how_words},
    id::AgentId,
};

/// One background task row tracked by [`Scene`] (#950).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskRow {
    pub id: u64,
    pub owner: AgentId,
    pub command: String,
    pub why: String,
    pub marked: bool,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    pub ended: Option<How>,
    pub lines: u64,
    pub last_line: String,
    /// True once the operator submits a prompt after this task ended (clears old ended rows).
    pub cleared: bool,
}

impl TaskRow {
    pub fn running(&self) -> bool {
        self.ended.is_none()
    }

    pub fn visible(&self) -> bool {
        self.running() || !self.cleared
    }

    pub fn state_words(&self) -> String {
        match self.ended {
            None => "running".to_owned(),
            Some(how) => how_words(how),
        }
    }
}

impl Scene {
    /// Visible background tasks (running, plus ended since the last operator prompt).
    pub fn visible_tasks(&self) -> Vec<&TaskRow> {
        self.tasks.iter().filter(|t| t.visible()).collect()
    }

    /// Running background tasks count.
    pub fn running_tasks(&self) -> usize {
        self.tasks.iter().filter(|t| t.running()).count()
    }

    /// Running marked tasks of the main agent (waiting for an outside job).
    pub fn running_marked_tasks(&self) -> Vec<&TaskRow> {
        self.tasks
            .iter()
            .filter(|t| t.owner == AgentId::MAIN && t.marked && t.running())
            .collect()
    }

    /// Elapsed milliseconds for a task row (whole-minute age in the view).
    pub fn task_age_ms(&self, row: &TaskRow) -> u64 {
        let end = row.ended_ms.unwrap_or(self.now_ms);
        end.saturating_sub(row.started_ms)
    }

    /// Clear ended task rows when the operator submits a new prompt (#950).
    pub(super) fn clear_ended_tasks(&mut self) {
        for task in &mut self.tasks {
            if !task.running() {
                task.cleared = true;
            }
        }
    }

    pub(super) fn task_view(&mut self, ev: &TaskView) {
        match ev {
            TaskView::Started {
                id,
                owner,
                command,
                why,
                marked,
                started_ms,
            } => {
                if !self.tasks.iter().any(|t| t.id == *id) {
                    self.tasks.push(TaskRow {
                        id: *id,
                        owner: *owner,
                        command: escape(command),
                        why: escape(why),
                        marked: *marked,
                        started_ms: *started_ms,
                        ended_ms: None,
                        ended: None,
                        lines: 0,
                        last_line: String::new(),
                        cleared: false,
                    });
                }
            }
            TaskView::Output {
                id,
                lines,
                last_line,
            } => {
                if let Some(row) = self.tasks.iter_mut().find(|t| t.id == *id) {
                    row.lines = *lines;
                    row.last_line = escape(last_line);
                }
            }
            TaskView::Ended { id, how, ended_ms } => {
                if let Some(row) = self.tasks.iter_mut().find(|t| t.id == *id) {
                    row.ended = Some(*how);
                    row.ended_ms = Some(*ended_ms);
                }
            }
            TaskView::Woken {
                note,
                wake_num,
                wake_limit,
            } => {
                let first_line = note.lines().next().unwrap_or("task ended");
                let mut row = block(AgentId::MAIN, BlockKind::Host, drawn(first_line), false);
                if let Some(n) = wake_num {
                    row.body = drawn(&format!("woken, {n} of {wake_limit}"));
                    row.lines = 1;
                }
                self.push(row);
            }
            TaskView::Held { wakes, limit } => {
                let head = format!(
                    "Writfold has woken {wakes} of {limit} times · it tells the model with your next prompt"
                );
                let row = block(AgentId::MAIN, BlockKind::Host, drawn(&head), false);
                self.push(row);
            }
            TaskView::Presence(presence) => {
                self.presence = presence.clone();
            }
        }
    }
}
