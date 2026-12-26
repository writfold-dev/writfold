//! One field of a receipt's JSON, read by its path, or why it is not what
//! a receipt holds there.
use serde_json::Value;

pub(super) fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, key| v.get(key))
}

pub(super) fn s(value: &Value, path: &[&str]) -> Result<String, String> {
    at(value, path)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is missing or not a one-line string", path.join(".")))
}

pub(super) fn n(value: &Value, path: &[&str]) -> Result<u64, String> {
    at(value, path)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{} is missing or not a count", path.join(".")))
}

pub(super) fn maybe_i(value: &Value, path: &[&str]) -> Result<Option<i64>, String> {
    match at(value, path) {
        Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("{} is not an integer", path.join("."))),
        None => Err(format!("{} is missing", path.join("."))),
    }
}

pub(super) fn flag(value: &Value, path: &[&str]) -> Result<bool, String> {
    at(value, path)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{} is missing or not true/false", path.join(".")))
}

/// `command.unknown_exit`: absent is none listed.
pub(super) fn exit_list(value: &Value) -> Result<Vec<i32>, String> {
    match at(value, &["command", "unknown_exit"]) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|i| i.as_i64().and_then(|n| i32::try_from(n).ok()))
            .collect::<Option<Vec<i32>>>()
            .ok_or_else(|| "command.unknown_exit is not a list of exit statuses".into()),
        Some(_) => Err("command.unknown_exit is not a list of exit statuses".into()),
    }
}

pub(super) fn strings(value: &Value, path: &[&str]) -> Result<Vec<String>, String> {
    let wrong = || format!("{} is not a non-empty list of strings", path.join("."));
    match at(value, path) {
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned).ok_or_else(wrong))
            .collect(),
        _ => Err(wrong()),
    }
}
