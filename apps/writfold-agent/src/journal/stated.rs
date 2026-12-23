//! The windows a response stated, as a journal line and a record line hold
//! them (#880): an absent part is an absent key.
use serde_json::{Map, Value, json};
use writfold_harness::event::{Resets, Stated, Window};

/// The windows as an array.
pub fn windows(stated: &Stated) -> Value {
    stated.windows.iter().map(window).collect()
}

fn window(window: &Window) -> Value {
    let mut keys = Map::new();
    keys.insert("name".to_owned(), window.name.clone().into());
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            keys.insert(key.to_owned(), value);
        }
    };
    put("length", window.length.map(Value::from));
    put("used", window.used.map(Value::from));
    put("left", window.left.map(|(left, of)| json!([left, of])));
    let resets = window.resets.as_ref().map(|resets| match resets {
        Resets::At(at) => json!({"at": at}),
        Resets::After(after, said) => json!({"after": after, "said": said}),
    });
    put("resets", resets);
    Value::Object(keys)
}

/// The statement of a line that arrived at `at`; none where it held none.
pub fn read(at: Option<u64>, windows: &Value) -> Option<Stated> {
    let windows: Vec<Window> = windows.as_array()?.iter().filter_map(one).collect();
    let at = at?;
    (!windows.is_empty()).then_some(Stated { at, windows })
}

fn one(value: &Value) -> Option<Window> {
    let resets = &value["resets"];
    let after = || {
        let said = resets["said"].as_str()?.to_owned();
        Some(Resets::After(resets["after"].as_u64()?, said))
    };
    Some(Window {
        name: value["name"].as_str()?.to_owned(),
        length: value["length"].as_u64(),
        used: value["used"].as_u64().and_then(|used| used.try_into().ok()),
        left: value["left"][0].as_u64().zip(value["left"][1].as_u64()),
        resets: resets["at"].as_u64().map(Resets::At).or_else(after),
    })
}
