//! The way back from `decode`: the arguments a model would have written for
//! a call the journal holds as `subject` and `args`. A resumed conversation
//! shows the model its own earlier calls in this form; decoding it gives the
//! same call (tested for every tool).
use serde_json::{Map, Value, json};
use writfold_harness::question::Question;

/// The object `args` holds, or an empty one.
fn object(args: &str) -> Map<String, Value> {
    match serde_json::from_str(args) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn spawn(who: &str, args: &str) -> Value {
    let mut map = object(args);
    let task = map.remove("task").unwrap_or_default();
    // Implied by a shared tree; the model never says it.
    map.remove("write");
    let key = match map.remove(crate::declared::PROFILE) {
        Some(_) => "profile",
        None => "name",
    };
    map.insert(key.into(), json!(who));
    map.insert("prompt".into(), task);
    Value::Object(map)
}

fn ask(text: &str, args: &str) -> Value {
    let Some(question) = Question::parse(text, args) else {
        return json!({"question": text, "options": []});
    };
    let options: Vec<Value> = (question.options.iter())
        .map(|(label, says)| json!({"label": label, "says": says}))
        .collect();
    json!({"question": text, "options": options, "many": question.many, "typed": question.typed})
}

fn read(path: &str, args: &str) -> Value {
    let (range, plain) = crate::tools::read::form(args);
    let mut map = serde_json::Map::new();
    map.insert("path".into(), json!(path));
    if !range.is_empty() {
        map.insert("range".into(), json!(range));
    }
    if plain {
        map.insert("plain".into(), json!(true));
    }
    Value::Object(map)
}

/// The arguments of a call of `tool`, as JSON text.
pub fn encode(tool: &str, subject: &str, args: &str) -> String {
    let with = |key: &str| {
        let mut map = object(args);
        map.insert(key.to_owned(), json!(subject));
        Value::Object(map)
    };
    match tool {
        "read" => read(subject, args),
        "search" => match subject.strip_prefix("--paths ") {
            Some(glob) => {
                let mut map = object(args);
                map.insert("paths".into(), json!(glob));
                Value::Object(map)
            }
            None => with("pattern"),
        },
        "edit" => {
            let map = object(args);
            if map.contains_key("changes") || map.contains_key("undo") {
                Value::Object(map)
            } else {
                with("path")
            }
        }
        "run" => with("command"),
        "web" => json!({"url": subject}),
        "kb" => json!({"line": subject}),
        "deliver" => json!({"candidate": subject}),
        "publish" => json!({"candidate": subject, "route": args}),
        "ask" => ask(subject, args),
        "spawn" => spawn(subject, args),
        "mail" => {
            if let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(args)
                && map.contains_key("text")
            {
                map.insert("to".into(), json!(subject));
                Value::Object(map)
            } else {
                json!({"to": subject, "text": args})
            }
        }
        "adopt" | "stop" | "hand_over" => json!({"agent": subject}),
        "wait" => Value::Object(object(args)),
        // The subject is the message's first line, which `args` holds whole.
        "commit" | "worktree" | "push" | "forward" | "merge" => Value::Object(object(args)),
        "report" => {
            // The host added the model; the model never says it.
            let mut map = object(args);
            map.remove("model");
            Value::Object(map)
        }
        "compose" => Value::Object(object(args)),
        _ => json!({"id": subject}),
    }
    .to_string()
}
