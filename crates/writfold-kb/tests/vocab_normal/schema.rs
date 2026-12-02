//! A small checker for the JSON Schema on `docs/writfold/vocabulary-grammar.md`
//! (the keywords the page uses: `type`, `enum`, `const`, `pattern` for the
//! two hex forms, `items`, `properties`, `required`). It also refuses a key
//! the page does not list, so the page and the code cannot drift apart.
use serde_json::Value;
use std::path::Path;

/// The JSON block under "## The normal form".
pub fn page_schema() -> Result<Value, Box<dyn std::error::Error>> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/writfold/vocabulary-grammar.md");
    let page = std::fs::read_to_string(path)?;
    let (_, after) = page
        .split_once("\n## The normal form")
        .ok_or("no section")?;
    let (_, block) = after.split_once("```json\n").ok_or("no json block")?;
    let (block, _) = block.split_once("\n```").ok_or("unclosed block")?;
    Ok(serde_json::from_str(block)?)
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn hex_of(text: &str, len: usize) -> bool {
    text.len() == len && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn typed(schema: &Value, value: &Value) -> bool {
    match &schema["type"] {
        Value::String(t) => t == kind_of(value),
        Value::Array(ts) => ts.iter().any(|t| t == kind_of(value)),
        _ => true,
    }
}

/// Every fault of `value` against `schema`, at a path.
pub fn faults(schema: &Value, value: &Value, at: &str, out: &mut Vec<String>) {
    if !typed(schema, value) {
        out.push(format!(
            "{at}: {} is not {}",
            kind_of(value),
            schema["type"]
        ));
        return;
    }
    if let Some(c) = schema.get("const").filter(|c| *c != value) {
        out.push(format!("{at}: not {c}"));
    }
    if let Some(Value::Array(words)) = schema.get("enum").filter(|w| !words_has(w, value)) {
        out.push(format!("{at}: {value} not in {words:?}"));
    }
    if let (Some(p), Some(s)) = (schema["pattern"].as_str(), value.as_str()) {
        let len = if p.contains("{64}") { 64 } else { 16 };
        if !hex_of(s, len) {
            out.push(format!("{at}: {s:?} is not {len} hex digits"));
        }
    }
    if let (Some(item), Some(list)) = (schema.get("items"), value.as_array()) {
        for (i, v) in list.iter().enumerate() {
            faults(item, v, &format!("{at}[{i}]"), out);
        }
    }
    if let (Some(Value::Object(props)), Value::Object(map)) = (schema.get("properties"), value) {
        for key in map.keys().filter(|k| !props.contains_key(*k)) {
            out.push(format!("{at}: key {key:?} is not in the schema"));
        }
        for (key, sub) in props {
            if let Some(v) = map.get(key) {
                faults(sub, v, &format!("{at}.{key}"), out);
            }
        }
    }
    for key in schema["required"].as_array().into_iter().flatten() {
        let name = key.as_str().unwrap_or_default();
        if value.get(name).is_none() {
            out.push(format!("{at}: missing {name:?}"));
        }
    }
}

fn words_has(words: &Value, value: &Value) -> bool {
    words.as_array().is_some_and(|w| w.contains(value))
}
