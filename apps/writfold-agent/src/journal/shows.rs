//! A call's resolved folders (#981) in the journal, beside the call.
use serde_json::{Value, json};
use writfold_harness::event::Shown;

/// Add `shows` to a call's object; nothing when it asks no folder.
pub(super) fn encode(shows: &[Shown], call: &mut Value) {
    if let (false, Value::Object(map)) = (shows.is_empty(), call) {
        let each = (shows.iter()).map(|shown| {
            json!({"path": shown.path, "write": shown.write, "signin": shown.signin,
                    "place": super::work::place(shown.place), "repos": shown.repos,
                    "own": shown.own})
        });
        map.insert("shows".into(), Value::Array(each.collect()));
    }
}

/// The folders of a journaled call; a journal from before them has none.
pub(super) fn decode(call: &Value) -> Result<Vec<Shown>, String> {
    let each = (call.get("shows").and_then(Value::as_array).into_iter()).flatten();
    each.map(one).collect()
}

fn one(value: &Value) -> Result<Shown, String> {
    let said = |key: &str| {
        (value.get(key).and_then(Value::as_bool)).ok_or_else(|| format!("a shown folder's {key}"))
    };
    let path = value.get("path").and_then(Value::as_str);
    Ok(Shown {
        path: path.ok_or("a shown folder's path")?.to_owned(),
        write: said("write")?,
        signin: said("signin")?,
        place: super::work::found(value.get("place"))?,
        // A journal from before them names none.
        own: value
            .get("own")
            .and_then(Value::as_bool)
            .unwrap_or_default(),
        repos: (value.get("repos").and_then(Value::as_u64))
            .and_then(|count| u32::try_from(count).ok())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_of_a_call_are_read_back_and_a_part_missing_is_refused() {
        let shows = vec![Shown {
            path: "/h/.rustup".into(),
            write: false,
            signin: true,
            place: writfold_harness::event::WorkPlace {
                holds_home: false,
                holds_tree: false,
                sign_in: true,
                tool_root: false,
                reserved: false,
                unlooked: false,
            },
            repos: 2,
            own: true,
        }];
        let mut call = json!({});
        encode(&shows, &mut call);
        assert_eq!(decode(&call), Ok(shows));
        assert_eq!(decode(&json!({})), Ok(Vec::new()));
        assert!(decode(&json!({"shows": [{"path": "/x"}]})).is_err());
    }
}
