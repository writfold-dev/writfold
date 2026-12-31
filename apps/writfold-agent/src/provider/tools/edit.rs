//! Schema and argument decoder for `edit` (#455, #1584, #1736).
use serde_json::{Value, json};

fn text(about: &str) -> Value {
    json!({"type": "string", "description": about})
}

fn string(value: &Value, key: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("argument {key:?} is missing or not a string"))
}

/// JSON schema parameters for `edit`.
pub(super) fn schema() -> (&'static str, Value) {
    let description = "Change one or several files. `before` and `after`: replace one exact unique occurrence (no read required first; if you hold a view, it must be current). `edits`: several such replacements in order. `create`: write a new file; never overwrites. `write`: write a whole file (absent, or requires a current whole-file view). `delete`: remove a file (requires a current whole-file view). `move`: move a file to an absent target on the same filesystem. `changes`: apply several file changes with one decision before the first write.";
    let edit_item = json!({
        "type": "object",
        "properties": {
            "before": text("the exact text to replace"),
            "after": text("the replacement")
        },
        "required": ["before", "after"],
        "additionalProperties": false
    });
    let params = json!({
        "path": text("path relative to the work tree, or the full path of a file in a work folder"),
        "before": text("the exact text to replace"),
        "after": text("the replacement"),
        "edits": {"type": "array", "description": "replacements applied together, in order", "items": edit_item},
        "create": text("the text of a new file at `path`"),
        "write": text("whole new text for `path` (absent or requires whole-file view)"),
        "delete": {"type": "boolean", "description": "true to delete `path` (requires whole-file view)"},
        "move": text("destination path to move `path` to (target must be absent)"),
        "undo": {"type": "integer", "description": "undo one prior edit call of yours by call number (refused if any file changed since)"},
        "changes": {
            "type": "array",
            "description": "several file changes decided together before the first write",
            "items": {
                "type": "object",
                "properties": {
                    "path": text("path of the file to change"),
                    "before": text("the exact text to replace"),
                    "after": text("the replacement"),
                    "edits": {"type": "array", "items": edit_item},
                    "create": text("the text of a new file"),
                    "write": text("whole new text for `path`"),
                    "delete": {"type": "boolean"},
                    "move": text("destination path to move `path` to")
                },
                "required": ["path"],
                "additionalProperties": false
            }
        }
    });
    (description, params)
}

/// Validate one single-file edit form and return its canonical JSON object.
fn edit_one(value: &Value) -> Result<Value, String> {
    let has = |key: &str| value.get(key).is_some();
    let count = usize::from(has("before") || has("after"))
        + usize::from(has("edits"))
        + usize::from(has("create"))
        + usize::from(has("write"))
        + usize::from(has("delete"))
        + usize::from(has("move"));
    if count != 1 {
        return Err(
            "edit: give `before` and `after`, or `edits`, or `create`, or `write`, or `delete`, or `move`, and only one"
                .into(),
        );
    }
    if has("before") || has("after") {
        return Ok(json!({"before": string(value, "before")?, "after": string(value, "after")?}));
    }
    if has("edits") {
        let list = value["edits"]
            .as_array()
            .ok_or("edit: \"edits\" is not a list")?;
        let mut out = Vec::new();
        for item in list {
            let known = item
                .as_object()
                .is_some_and(|map| map.keys().all(|key| key == "before" || key == "after"));
            if !known {
                return Err("edit: each of \"edits\" is {\"before\", \"after\"}".into());
            }
            out.push(json!({"before": string(item, "before")?, "after": string(item, "after")?}));
        }
        return Ok(json!({ "edits": out }));
    }
    if has("create") {
        return Ok(json!({"create": string(value, "create")?}));
    }
    if has("write") {
        return Ok(json!({"write": string(value, "write")?}));
    }
    if has("delete") {
        if value["delete"].as_bool() != Some(true) {
            return Err("edit: `delete` must be true".into());
        }
        return Ok(json!({"delete": true}));
    }
    Ok(json!({"move": string(value, "move")?}))
}

/// Decode an `edit` call: single-file forms (`path` + one form), `changes`, or `undo`.
pub(super) fn call(value: &Value) -> Result<(String, String), String> {
    if let Some(id) = value.get("undo") {
        let other = [
            "path", "before", "after", "edits", "create", "write", "delete", "move", "changes",
        ]
        .iter()
        .any(|k| value.get(k).is_some());
        if other {
            return Err("edit: `undo` cannot be combined with other arguments".into());
        }
        let n = id
            .as_u64()
            .filter(|&n| n > 0)
            .ok_or("edit: `undo` must be a positive call number")?;
        return Ok((format!("undo:{n}"), json!({"undo": n}).to_string()));
    }
    if let Some(list) = value.get("changes") {
        let other = [
            "path", "before", "after", "edits", "create", "write", "delete", "move",
        ]
        .iter()
        .any(|k| value.get(k).is_some());
        if other {
            return Err("edit: `changes` cannot be combined with single-file arguments".into());
        }
        let items = list.as_array().ok_or("edit: \"changes\" is not a list")?;
        let mut out = Vec::with_capacity(items.len());
        let mut first_path = String::new();
        for item in items {
            let obj = item
                .as_object()
                .ok_or("edit: each entry of \"changes\" must be an object")?;
            let allowed = [
                "path", "before", "after", "edits", "create", "write", "delete", "move",
            ];
            if let Some(extra) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
                return Err(format!("edit: unknown argument {extra:?} in \"changes\""));
            }
            let path = string(item, "path")?;
            if first_path.is_empty() {
                first_path.clone_from(&path);
            }
            let mut body = edit_one(item)?;
            if let Some(map) = body.as_object_mut() {
                map.insert("path".to_owned(), Value::String(path));
            }
            out.push(body);
        }
        let subject = match out.len() {
            0 => "0 files".to_owned(),
            1 => first_path,
            n => format!("{n} files"),
        };
        return Ok((subject, json!({"changes": out}).to_string()));
    }
    Ok((string(value, "path")?, edit_one(value)?.to_string()))
}
