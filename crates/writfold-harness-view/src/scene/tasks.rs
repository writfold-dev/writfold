//! The background tasks' rows (#989): an ended one stays until the
//! operator's next prompt.
use super::Scene;
use writfold_harness::event::TaskLine;

impl Scene {
    pub(super) fn task_rows(&mut self, rows: &[TaskLine], unwoken: Option<u32>) {
        self.tasks = (rows.iter())
            .filter(|task| !self.seen_tasks.contains(&task.id))
            .cloned()
            .collect();
        self.unwoken = unwoken;
    }

    /// The operator spoke: the ends on screen have been seen.
    pub(super) fn tasks_seen(&mut self) {
        let ended = self.tasks.iter().filter(|task| task.ended.is_some());
        self.seen_tasks.extend(ended.map(|task| task.id));
        self.tasks.retain(|task| task.ended.is_none());
        self.unwoken = None;
    }

    /// How many tasks run.
    pub fn running_tasks(&self) -> usize {
        (self.tasks.iter())
            .filter(|task| task.ended.is_none())
            .count()
    }
}
