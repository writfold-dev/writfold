//! The tools as the model sees them, and the way back: a call's JSON
//! arguments become the `subject` and `args` the engine and the tools
//! know. Only the five session tools exist; any other name, and arguments
//! that are not exactly the documented object, are refused before the
//! engine hears of the call.
use serde_json::{Value, json};
use writfold_harness::tool::Kind;

/// A call as the engine takes it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decoded {
    pub tool: &'static str,
    pub kind: Kind,
    pub subject: String,
    pub args: String,
}

fn function(name: &str, about: &str, properties: &Value, required: &[&str]) -> Value {
    json!({"type": "function", "name": name, "description": about, "strict": false,
           "parameters": {"type": "object", "properties": properties,
                          "required": required, "additionalProperties": false}})
}

/// The tool list sent with every request, in a fixed order.
pub fn definitions() -> Vec<Value> {
    let text = |about: &str| json!({"type": "string", "description": about});
    vec![
        function(
            "read",
            "Read lines of a file in the work tree.",
            &json!({"path": text("path relative to the work tree"),
                    "range": text("optional lines, such as L10-L40")}),
            &["path"],
        ),
        function(
            "edit",
            "Replace one exact occurrence of `before` with `after` in a file you have read.",
            &json!({"path": text("path relative to the work tree"),
                    "before": text("the exact text to replace"),
                    "after": text("the replacement")}),
            &["path", "before", "after"],
        ),
        function(
            "run",
            "Run one contained shell command in the work tree.",
            &json!({"command": text("the command line"),
                    "write": {"type": "boolean"}, "network": {"type": "boolean"},
                    "timeout_s": {"type": "integer"}}),
            &["command"],
        ),
        function(
            "kb",
            "Run one `writfold kb` verb line, such as `find topic`.",
            &json!({"line": text("the verb and its arguments, without `writfold kb`")}),
            &["line"],
        ),
        function(
            "skill",
            "Load a declared skill by its ID.",
            &json!({"id": text("the skill ID")}),
            &["id"],
        ),
    ]
}

fn string(value: &Value, key: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("argument {key:?} is missing or not a string"))
}

/// Read the model's call. Unknown names and unknown or ill-typed
/// arguments are errors: nothing partial reaches the engine.
pub fn decode(name: &str, arguments: &str) -> Result<Decoded, String> {
    let value: Value =
        serde_json::from_str(arguments).map_err(|_| format!("{name}: arguments are not JSON"))?;
    let given = value.as_object().ok_or("arguments are not an object")?;
    let (tool, kind, allowed): (&'static str, Kind, &[&str]) = match name {
        "read" => ("read", Kind::Read, &["path", "range"]),
        "edit" => ("edit", Kind::Write, &["path", "before", "after"]),
        "run" => (
            "run",
            Kind::Shell,
            &["command", "write", "network", "timeout_s"],
        ),
        "kb" => ("kb", Kind::Kb, &["line"]),
        "skill" => ("skill", Kind::Skill, &["id"]),
        other => return Err(format!("no tool named {other:?}")),
    };
    if let Some(extra) = given.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("{name}: unknown argument {extra:?}"));
    }
    let optional = |key: &str| value[key].as_str().unwrap_or("").to_owned();
    let (subject, args) = match tool {
        "read" => (string(&value, "path")?, optional("range")),
        "edit" => (
            string(&value, "path")?,
            json!({"before": string(&value, "before")?, "after": string(&value, "after")?})
                .to_string(),
        ),
        "run" => {
            let flags = json!({"write": value["write"], "network": value["network"],
                               "timeout_s": value["timeout_s"]});
            (string(&value, "command")?, flags.to_string())
        }
        "kb" => (string(&value, "line")?, String::new()),
        _ => (string(&value, "id")?, String::new()),
    };
    Ok(Decoded {
        tool,
        kind,
        subject,
        args,
    })
}
