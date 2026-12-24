//! What background tasks add to the tools (#989): `background` on `run`,
//! and the `task` tool. Offered only once the box says that a call lasts.
use super::function;
use serde_json::{Value, json};

pub(super) fn declare(list: &mut Vec<Value>) {
    let run = list.iter_mut().find(|one| one["name"] == "run");
    if let Some(properties) = run.and_then(|run| run["parameters"]["properties"].as_object_mut()) {
        let about = "true: leave the command running as a task and return at once, for a server or a watcher. It is always sandboxed and the work tree is read-only to it; `write` gives it the folders Git ignores. No `timeout_s`. Read its output with `task`: it never arrives by itself.";
        properties.insert(
            "background".into(),
            json!({"type": "boolean", "description": about}),
        );
    }
    list.push(function(
        "task",
        "Read, wait for or stop a task that `run` with `background` started. `read` gives the output since you last read it; `wait` returns when the task ends or writes a line, or after `seconds`; `stop` ends it. `read` with the path `task:N` reads any lines of what was kept.",
        &json!({"id": {"type": "integer", "description": "the task's number"},
                "do": {"type": "string", "enum": ["read", "wait", "stop"]},
                "seconds": {"type": "integer", "description": "for `wait`: 60 when left out, 600 at most"}}),
        &["id", "do"],
    ));
}

#[cfg(test)]
mod tests {
    use super::super::declarations;

    #[test]
    fn a_task_is_offered_only_when_it_may_be_started() {
        let offered = |lasting| {
            let list = declarations(lasting);
            let run = list.iter().find(|one| one["name"] == "run");
            let background =
                run.is_some_and(|run| run["parameters"]["properties"].get("background").is_some());
            (background, list.iter().any(|one| one["name"] == "task"))
        };
        assert_eq!(offered(false), (false, false));
        assert_eq!(offered(true), (true, true));
    }
}
