//! A call's effects (#1350) in the journal, beside the call: a replay reads
//! them and never classifies.
use serde_json::{Value, json};
use writfold_harness::event::Said;
use writfold_harness::wants::{Act, At, Want, Wants};

const ACTS: [(Act, &str); 18] = [
    (Act::Read, "read"),
    (Act::Write, "write"),
    (Act::Run, "run"),
    (Act::Reach, "reach"),
    (Act::Fetch, "fetch"),
    (Act::Send, "send"),
    (Act::Commit, "commit"),
    (Act::Push, "push"),
    (Act::Publish, "publish"),
    (Act::Deliver, "deliver"),
    (Act::Report, "report"),
    (Act::Kb, "kb"),
    (Act::Gate, "gate"),
    (Act::Plan, "plan"),
    (Act::Skill, "skill"),
    (Act::Spawn, "spawn"),
    (Act::Mail, "mail"),
    (Act::Ask, "ask"),
];

const PLACES: [(At, &str); 4] = [
    (At::Tree, "tree"),
    (At::Reserved, "reserved"),
    (At::Beyond, "beyond"),
    (At::Guarded, "guarded"),
];

fn word<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> &'static str {
    let found = table.iter().find(|(one, _)| *one == value);
    found.map_or("", |(_, word)| word)
}

fn value<T: Copy>(table: &[(T, &'static str)], at: &Value) -> Result<T, String> {
    let word = at.as_str().unwrap_or_default();
    (table.iter().find(|(_, one)| *one == word))
        .map(|(value, _)| *value)
        .ok_or_else(|| format!("an unknown word of an effect: {word:?}"))
}

fn list(wants: &[Want]) -> Value {
    let one = |want: &Want| json!([word(&ACTS, want.act), word(&PLACES, want.at), want.name]);
    Value::Array(wants.iter().map(one).collect())
}

/// Add `wants` to a call's object; nothing for a call no tool was asked of.
pub(super) fn encode(said: Option<&Said>, call: &mut Value) {
    let (Some(said), Value::Object(map)) = (said, call) else {
        return;
    };
    let value = match said {
        Ok(wants) => json!({"must": list(&wants.must), "would": list(&wants.would)}),
        Err(why) => json!({"unread": why}),
    };
    map.insert("wants".into(), value);
}

fn wants(at: &Value) -> Result<Vec<Want>, String> {
    let wrong = || "an effect is [act, place, name]".to_owned();
    let each = at.as_array().ok_or_else(wrong)?;
    each.iter()
        .map(|one| {
            let name = one[2].as_array().ok_or_else(wrong)?;
            let name = (name.iter())
                .map(|part| part.as_str().map(str::to_owned).ok_or_else(wrong))
                .collect::<Result<_, _>>()?;
            Ok(Want::new(
                value(&ACTS, &one[0])?,
                value(&PLACES, &one[1])?,
                name,
            ))
        })
        .collect()
}

pub(super) fn decode(call: &Value) -> Result<Option<Said>, String> {
    let Some(at) = call.get("wants") else {
        return Ok(None);
    };
    if let Some(why) = at.get("unread") {
        let why = why.as_str().ok_or("an unread call's reason")?;
        return Ok(Some(Err(why.to_owned())));
    }
    Ok(Some(Ok(Box::new(Wants {
        must: wants(&at["must"])?,
        would: wants(&at["would"])?,
    }))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calls_effects_are_read_back_and_an_unknown_word_is_refused() {
        let name = vec!["a".to_owned(), "b".to_owned()];
        let wants = Wants {
            must: (ACTS.iter())
                .map(|(act, _)| Want::new(*act, At::Guarded, name.clone()))
                .collect(),
            would: PLACES
                .map(|(at, _)| Want::new(Act::Run, at, Vec::new()))
                .into(),
        };
        for said in [Ok(Box::new(wants)), Err("no address".to_owned())] {
            let mut call = json!({});
            encode(Some(&said), &mut call);
            assert_eq!(decode(&call), Ok(Some(said)));
        }
        assert_eq!(decode(&json!({})), Ok(None));
        let odd = json!({"wants": {"must": [["fly", "tree", []]], "would": []}});
        assert!(decode(&odd).is_err());
    }
}
