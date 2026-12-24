//! The hook input of a stop site, and the draft written from it.
use super::event_input;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_harness::site::Verdict;

/// The stop hook's input: never `stop_hook_active`, so Core blocks while
/// a rule is unmet and the engine alone bounds the turn.
pub(super) fn stop_input(session: &str, cwd: &Path, said: Option<&str>) -> Map<String, Value> {
    let said = said.map(str::trim).filter(|text| !text.is_empty());
    let mut input = event_input("Stop", session, cwd, &[]);
    input.insert("stop_hook_active".into(), Value::Bool(false));
    input.insert(
        "last_assistant_message".into(),
        Value::from(said.unwrap_or("(no text this turn)")),
    );
    input
}

/// The facts of a turn's end (#989): `task.running:<id>` for each of the
/// judged agent's background tasks that runs.
pub(super) fn running(input: &mut Map<String, Value>, tasks: Option<&Vec<u64>>) {
    let facts = facts(tasks);
    if !facts.is_empty() {
        input.insert(writfold_kb::guard::TASKS.into(), facts.into());
    }
}

pub(super) fn facts(tasks: Option<&Vec<u64>>) -> Vec<String> {
    let tasks = tasks.into_iter().flatten();
    tasks.map(|id| format!("task.running:{id}")).collect()
}

impl super::CorePolicy {
    /// Core's checkpoint draft for `event`; a draft that cannot be written
    /// refuses. A draft is never a checkpoint: `kb checkpoint` decides.
    pub(super) fn draft(&self, event: &str, input: &Map<String, Value>) -> Result<(), Verdict> {
        writfold_kb::hook::draft(event, &self.ws, input, &self.cwd, self.now())
            .map(|_| ())
            .map_err(|why| {
                Verdict::deny(
                    &format!("the checkpoint draft was not written at {event}: {why}"),
                    "put the KB under Git (git init) and free its Git directory",
                )
            })
    }
}
