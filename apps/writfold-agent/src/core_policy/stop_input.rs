//! The hook input of a stop site.
use super::event_input;
use serde_json::{Map, Value};
use std::path::Path;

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
