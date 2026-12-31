//! The fleet tools (#526, #552, #1839, #1840): `spawn`, `mail`, `adopt`,
//! `wait`, `stop`, and `hand_over`.
use crate::declared::PROFILE;
use serde_json::{Value, json};

fn text(about: &str) -> Value {
    json!({"type": "string", "description": about})
}

/// `mail` as the provider is told of it (in fixed list 1, #1066, #1843).
pub(super) fn mail_definition() -> Value {
    super::function(
        "mail",
        "Message an agent (`main/NAME`); writing to a resting child you own continues it.",
        &json!({"to": text("agent address"),
                "text": text("message"),
                "requests": {"type": "integer", "minimum": 1, "description": "optional request budget when continuing a resting child"}}),
        &["to", "text"],
    )
}

/// `spawn`, `adopt`, `wait`, `stop`, and `hand_over` (in fixed list 3).
pub(super) fn definitions(allowance: u64) -> Vec<Value> {
    let spawn = format!(
        "Start a child agent on one task. Without `background`, waits for its first turn's report; with `background: true`, returns its address at once and the child's turn is owned by your turn. After a turn ends the child rests (keeping its context and tree) until continued via `mail`, closed via `stop`/`adopt`, or the session ends. A turn may spend {allowance} model requests, children's included. Give `profile` or `name` (1-32 lower-case ASCII slug, letter first), and only one. With no `tree` it only reads; `tree` \"shared\" lends write for the turn; `tree` \"own\" gives it a Git worktree sealed when closed and taken with `adopt`. A child's commands run in the sandbox unless it holds every right in `open`. `$HOME` there is not yours: give full paths, and name in the task every folder outside the work tree it must read."
    );
    vec![
        super::function(
            "spawn",
            &spawn,
            &json!({"profile": text("the ID of a declared agent profile"),
                    "name": text("a short name for a child with no profile"),
                    "model": text("the model the child runs on: one of those you were told a child may have, or your own; omit to use the session's"),
                    "effort": text("how hard that model thinks, such as `low`: one it is allowed; omit for the session's or the profile's"),
                    "prompt": text("the child's task, complete in itself: it sees nothing of this conversation"),
                    "requests": {"type": "integer", "minimum": 1,
                             "description": "how many model requests the child may make; omit for its share"},
                    "tree": {"type": "string", "enum": ["own", "shared"],
                             "description": "where the child may write; omit for a read-only child"},
                    "background": {"type": "boolean",
                             "description": "true to return its address at once and let it work in the background"},
                    "seconds": {"type": "integer", "minimum": 1,
                             "description": "optional deadline in seconds for the child's turn"},
                    "bound": {"type": "boolean",
                             "description": "true to show and approve the child's bound beforehand once; nothing inside asks again, anything outside is refused"},
                    "tools": {"type": "array", "items": {"type": "string"},
                             "description": "optional explicit tool list narrowing the child or plan step bound"},
                    "max_calls": {"type": "integer", "minimum": 1,
                             "description": "optional maximum number of tool calls permitted inside the bound"},
                    "step": text("optional plan step ID when starting a bounded worker for a plan step"),
                    "askable": {"type": "array", "items": {"type": "string"},
                                "description": "the effects the child may ask the operator for, by name; never more than you may ask"}}),
            &["prompt"],
        ),
        super::function(
            "adopt",
            "Take a child's work from its own tree into yours, once (closes a resting child first). Refused unless the child is yours, had a tree of its own, is not working, and no file it changed has changed in your tree since it began.",
            &json!({"agent": text("the child's address, such as `main/NAME`")}),
            &["agent"],
        ),
        super::function(
            "wait",
            "Wait for any handle in `handles` (owned child addresses) to end, or until `seconds` passes, or until mail arrives. Empty `handles` requires `seconds`. Answers `ended <path> <result>`, `due`, `woken`, or `nothing to wait for`.",
            &json!({"handles": {"type": "array", "items": {"type": "string"},
                                "description": "owned child addresses to wait on; empty only with `seconds`"},
                    "seconds": {"type": "integer", "minimum": 0,
                                "description": "optional deadline in seconds"}}),
            &[],
        ),
        super::function(
            "stop",
            "Stop and close an owned child agent (bounded; does not release its result directly).",
            &json!({"agent": text("the owned child's address, such as `main/NAME`")}),
            &["agent"],
        ),
        super::function(
            "hand_over",
            "Hand a live child turn to the session (from main) or up one level to your owner (from a child), moving its request reservation with it so your turn can end while it keeps working.",
            &json!({"agent": text("the live child's address, such as `main/NAME`")}),
            &["agent"],
        ),
    ]
}

/// A spawn's subject and its args object.
pub(super) fn spawn(value: &Value) -> Result<(String, String), String> {
    let mut args = serde_json::Map::new();
    let who = match (value.get("profile"), value.get("name")) {
        (Some(_), None) => {
            args.insert(PROFILE.into(), json!(true));
            super::string(value, "profile")?
        }
        (None, Some(_)) => super::string(value, "name")?,
        _ => return Err("spawn: give `profile` or `name`, and only one".into()),
    };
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
    for key in ["model", "effort", "step"] {
        if value.get(key).is_some() {
            args.insert(key.into(), json!(super::string(value, key)?));
        }
    }
    if let Some(count) = value.get("requests") {
        let count = count
            .as_u64()
            .filter(|count| *count > 0)
            .ok_or("spawn: \"requests\" is a whole number of at least 1")?;
        args.insert("requests".into(), json!(count));
    }
    if let Some(bg) = value.get("background") {
        let bg = bg
            .as_bool()
            .ok_or("spawn: \"background\" must be true or false")?;
        args.insert("background".into(), json!(bg));
    }
    if let Some(secs) = value.get("seconds") {
        let secs = secs
            .as_u64()
            .filter(|s| *s > 0)
            .ok_or("spawn: \"seconds\" is a whole number of at least 1")?;
        args.insert("seconds".into(), json!(secs));
    }
    if let Some(bound) = value.get("bound") {
        let bound = bound
            .as_bool()
            .ok_or("spawn: \"bound\" must be true or false")?;
        args.insert("bound".into(), json!(bound));
    }
    if let Some(cap) = value.get("max_calls") {
        let cap = cap
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("spawn: \"max_calls\" is a whole number of at least 1")?;
        args.insert("max_calls".into(), json!(cap));
    }
    if let Some(list) = value.get("tools") {
        let names = list
            .as_array()
            .and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or("spawn: \"tools\" is a list of names")?;
        args.insert("tools".into(), json!(names));
    }
    if let Some(list) = value.get("askable") {
        let names = list
            .as_array()
            .and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or("spawn: \"askable\" is a list of names")?;
        args.insert("askable".into(), json!(names));
    }
    Ok((who, Value::Object(args).to_string()))
}

/// A mail's subject (the address) and args (plain text, or JSON when `requests` is named).
pub(super) fn mail(value: &Value) -> Result<(String, String), String> {
    let to = super::string(value, "to")?;
    let text = super::string(value, "text")?;
    if let Some(req) = value.get("requests") {
        let req = req
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("mail: \"requests\" is a whole number of at least 1")?;
        return Ok((to, json!({"text": text, "requests": req}).to_string()));
    }
    Ok((to, text))
}

/// An adopt's subject: the child's address.
pub(super) fn adopt(value: &Value) -> Result<(String, String), String> {
    Ok((super::string(value, "agent")?, String::new()))
}

/// A wait's subject (summary of handles) and JSON args.
pub(super) fn wait(value: &Value) -> Result<(String, String), String> {
    let mut args = serde_json::Map::new();
    let mut handles = Vec::new();
    if let Some(list) = value.get("handles") {
        let arr = list
            .as_array()
            .and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or("wait: \"handles\" is a list of addresses")?;
        handles = arr.into_iter().map(str::to_owned).collect();
        args.insert("handles".into(), json!(handles));
    }
    if let Some(secs) = value.get("seconds") {
        let secs = secs
            .as_u64()
            .ok_or("wait: \"seconds\" is a non-negative integer")?;
        args.insert("seconds".into(), json!(secs));
    }
    let subject = if handles.is_empty() {
        "timer".to_owned()
    } else {
        handles.join(", ")
    };
    Ok((subject, Value::Object(args).to_string()))
}

/// A stop's subject: the child's address.
pub(super) fn stop(value: &Value) -> Result<(String, String), String> {
    Ok((super::string(value, "agent")?, String::new()))
}

/// A hand_over's subject: the live child's address.
pub(super) fn hand_over(value: &Value) -> Result<(String, String), String> {
    Ok((super::string(value, "agent")?, String::new()))
}
