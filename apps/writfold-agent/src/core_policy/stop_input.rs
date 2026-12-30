//! The hook input of a stop or lifecycle site.
use serde_json::{Map, Value};
use std::path::Path;

/// A hook input for `event` with these string fields.
pub(super) fn event_input(
    event: &str,
    session: &str,
    cwd: &Path,
    fields: &[(&str, &str)],
) -> Map<String, Value> {
    let mut input = Map::new();
    input.insert("hook_event_name".into(), Value::from(event));
    input.insert("session_id".into(), Value::from(session));
    input.insert("cwd".into(), Value::from(cwd.display().to_string()));
    for (key, value) in fields {
        input.insert((*key).into(), Value::from(*value));
    }
    input
}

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
