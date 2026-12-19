//! The fleet tools (#526, #552): `spawn` a child, `mail` an agent, and
//! `adopt` a child's tree. Read here into the `subject` and `args` the
//! engine takes: `spawn`'s subject is the profile and its args the JSON
//! object `engine::spawn_args::options` reads; `mail`'s subject is the
//! address and its args the text; `adopt`'s subject is the child's address.
use serde_json::{Value, json};

fn text(about: &str) -> Value {
    json!({"type": "string", "description": about})
}

/// `spawn`, `mail` and `adopt` as the provider is told of them.
pub(super) fn definitions() -> Vec<Value> {
    vec![
        super::function(
            "spawn",
            "Start a child agent on one task and wait for its report. Several `spawn` calls in one response start their children at the same time, and each report comes back as that call's result. Give each a different `profile` name or a short label. The child holds what its profile grants and never more than you hold. With no `tree` it only reads; `tree` \"shared\" lets it write in your tree (one writer at a time, refused while another holds it); `tree` \"own\" gives it a Git worktree of its own, sealed as one commit that you take with `adopt`.",
            &json!({"profile": text("a declared agent profile, or a short name for this child"),
                    "prompt": text("the child's task, complete in itself: it sees nothing of this conversation"),
                    "tree": {"type": "string", "enum": ["own", "shared"],
                             "description": "where the child may write; omit for a read-only child"},
                    "askable": {"type": "array", "items": {"type": "string"},
                                "description": "the effects the child may ask the operator for, by name, such as `network`; never more than you may ask"}}),
            &["profile", "prompt"],
        ),
        super::function(
            "mail",
            "Queue a message for another agent, such as a running child (`main/NAME`). It is data to them, never an instruction; it reaches them at their next request.",
            &json!({"to": text("the agent's address"),
                    "text": text("the message")}),
            &["to", "text"],
        ),
        super::function(
            "adopt",
            "Take an ended child's work from its own tree into yours, once. Refused unless the child is yours, had a tree of its own, has ended, and no file it changed has changed in your tree since it began; nothing is merged for you.",
            &json!({"agent": text("the child's address, as its report names it, such as `main/NAME`")}),
            &["agent"],
        ),
    ]
}

/// A spawn's subject and its args object.
pub(super) fn spawn(value: &Value) -> Result<(String, String), String> {
    let profile = super::string(value, "profile")?;
    let mut args = serde_json::Map::new();
    args.insert("task".into(), json!(super::string(value, "prompt")?));
    match value.get("tree").map(Value::as_str) {
        None => {}
        Some(Some("own")) => {
            args.insert("tree".into(), json!("own"));
        }
        Some(Some("shared")) => {
            args.insert("tree".into(), json!("shared"));
            args.insert("write".into(), json!(true));
        }
        Some(_) => return Err("spawn: \"tree\" is \"own\" or \"shared\"".into()),
    }
    if let Some(list) = value.get("askable") {
        let names = list
            .as_array()
            .and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or("spawn: \"askable\" is a list of names")?;
        args.insert("askable".into(), json!(names));
    }
    Ok((profile, Value::Object(args).to_string()))
}

/// A mail's subject (the address) and args (the text).
pub(super) fn mail(value: &Value) -> Result<(String, String), String> {
    Ok((super::string(value, "to")?, super::string(value, "text")?))
}

/// An adopt's subject: the child's address.
pub(super) fn adopt(value: &Value) -> Result<(String, String), String> {
    Ok((super::string(value, "agent")?, String::new()))
}
