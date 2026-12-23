//! The parts of a declaration as the normal form holds them (#306, #323):
//! the value a part's digest is taken over, and the listing of the parts a
//! declaration has. Pure over [`serde_json::Value`]. Tested IO.
use super::vref::{End, Part};
use serde_json::Value;

/// The part of an entry, as the value its digest is taken over.
pub(super) fn part_value(entry: &Value, part: &Part) -> Option<Value> {
    let item = |list: &str, test: &dyn Fn(&Value) -> bool| {
        let found = entry.get(list)?.as_array()?.iter().find(|i| test(i))?;
        Some(found.clone())
    };
    match part {
        Part::Field(k) => {
            let mut f = item("fields", &|i| i["key"].as_str() == Some(k))?;
            f.as_object_mut()?.remove("from");
            Some(f)
        }
        Part::State(s) => item("states", &|i| i["state"].as_str() == Some(s)),
        Part::Edge(a, b) => item("edges", &|i| {
            i["from"].as_str() == Some(a) && i["to"].as_str() == Some(b)
        }),
        Part::End(End::From) => entry.get("from").cloned(),
        Part::End(End::To) => entry.get("to").cloned(),
    }
}

/// The parts of the cited part's class an entry has, as people write
/// them: its field keys, its states, its edges as `a -> b`.
pub(super) fn listing(entry: &Value, part: &Part) -> Vec<String> {
    let list = match part {
        Part::Field(_) => "fields",
        Part::State(_) => "states",
        Part::Edge(..) => "edges",
        Part::End(_) => {
            // A relation with `pairs` has neither (#941).
            let held = ["from", "to"]
                .into_iter()
                .filter(|k| entry.get(k).is_some());
            return held.map(str::to_owned).collect();
        }
    };
    let text = |i: &Value, key: &str| i[key].as_str().map(str::to_owned);
    let one = |i: &Value| match part {
        Part::Field(_) => text(i, "key"),
        Part::State(_) => text(i, "state"),
        _ => Some(format!("{} -> {}", text(i, "from")?, text(i, "to")?)),
    };
    let items = entry.get(list).and_then(Value::as_array);
    items.map_or_else(Vec::new, |a| a.iter().filter_map(one).collect())
}
