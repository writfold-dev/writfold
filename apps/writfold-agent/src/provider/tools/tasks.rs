//! Model-visible `task` tool schema and `run` background/wake properties (#989).
//! Attached only when `[tasks] on = true` so default requests are byte-equal.
use serde_json::{Value, json};

pub(super) fn attach(list: &mut Vec<Value>) {
    if let Some(run) = list.iter_mut().find(|one| one["name"] == "run")
        && let Some(props) = run["parameters"]["properties"].as_object_mut()
    {
        if let Some(desc) = props
            .get("timeout_s")
            .and_then(|v| v.get("description"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            props["timeout_s"]["description"] = json!(format!(
                "{desc}; foreground only (cannot be used with `background`: true)"
            ));
        }
        props.insert(
            "background".to_owned(),
            json!({"type": "boolean", "description": "run in the background and return a task number at once; cannot be combined with `timeout_s`, `write` folder lists, or `outside` (outside open mode); work tree stays read-only (ignored folders writable with `write`: true)"}),
        );
        props.insert(
            "wake".to_owned(),
            json!({"type": "boolean", "description": "with `background`: true on main agent only: wake the agent when this task ends"}),
        );
    }
    list.push(definition());
}

fn definition() -> Value {
    json!({
        "type": "function",
        "name": "task",
        "description": "Inspect, wait on, or stop a background task started with `run` (`background: true`).",
        "strict": false,
        "parameters": {
            "type": "object",
            "properties": {
                "id": {"type": "integer", "description": "task number returned by `run`"},
                "do": {"type": "string", "enum": ["read", "wait", "stop"], "description": "read new output, wait for output/end, or stop the task"},
                "until": {"type": "string", "enum": ["line", "end"], "description": "with do=\"wait\": \"end\" waits until process exit; default returns on new output or exit"},
                "timeout_s": {"type": "integer", "description": "with do=\"wait\": seconds to wait before returning (default 60, max 3600)"}
            },
            "required": ["id", "do"],
            "additionalProperties": false
        }
    })
}
