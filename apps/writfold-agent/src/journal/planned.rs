//! A commit as it was planned (#853) in the journal, beside the call.
use serde_json::{Value, json};
use writfold_core::native::commit::Place;
use writfold_harness::event::PlannedCommit;

const PLACES: [(Place, &str); 4] = [
    (Place::Inside, "inside"),
    (Place::Reserved, "reserved"),
    (Place::Outside, "outside"),
    (Place::Missing, "missing"),
];

/// Add `commit` to a call's object; nothing for any other call.
pub(super) fn encode(plan: Option<&PlannedCommit>, call: &mut Value) {
    let (Some(plan), Value::Object(map)) = (plan, call) else {
        return;
    };
    let places: Vec<&str> = (plan.places.iter())
        .filter_map(|place| PLACES.iter().find(|(known, _)| known == place))
        .map(|(_, name)| *name)
        .collect();
    map.insert(
        "commit".into(),
        json!({"folder": plan.folder, "branch": plan.branch, "fresh": plan.fresh, "parent": plan.parent,
               "places": places, "files": plan.files, "hooks": plan.hooks,
               "barred": plan.barred}),
    );
}

/// The plan of a journaled call, if it has one.
pub(super) fn decode(call: &Value) -> Result<Option<Box<PlannedCommit>>, String> {
    call.get("commit").map(one).transpose()
}

fn one(value: &Value) -> Result<Box<PlannedCommit>, String> {
    let held = |key: &str| value.get(key).cloned().unwrap_or(Value::Null);
    let wrong = |why: serde_json::Error| format!("a planned commit: {why}");
    let names: Vec<String> = serde_json::from_value(held("places")).map_err(wrong)?;
    let places = (names.iter())
        .map(|name| {
            (PLACES.iter().find(|(_, known)| known == name))
                .map(|(place, _)| *place)
                .ok_or_else(|| format!("unknown place {name:?}"))
        })
        .collect::<Result<_, _>>()?;
    Ok(Box::new(PlannedCommit {
        folder: serde_json::from_value(held("folder")).map_err(wrong)?,
        branch: serde_json::from_value(held("branch")).map_err(wrong)?,
        fresh: serde_json::from_value(held("fresh")).map_err(wrong)?,
        parent: serde_json::from_value(held("parent")).map_err(wrong)?,
        places,
        files: serde_json::from_value(held("files")).map_err(wrong)?,
        hooks: serde_json::from_value(held("hooks")).map_err(wrong)?,
        barred: serde_json::from_value(held("barred")).map_err(wrong)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_commit_is_read_back_and_an_unknown_place_is_refused() -> Result<(), String> {
        let plan = PlannedCommit {
            folder: Some("/r/docs".into()),
            branch: Some("fix/x".into()),
            fresh: Some((true, false)),
            parent: None,
            places: vec![Place::Inside, Place::Missing],
            files: vec![("a".into(), "+1 -0".into())],
            hooks: vec!["pre-commit".into()],
            barred: Some("no".into()),
        };
        let mut call = json!({});
        encode(Some(&plan), &mut call);
        assert_eq!(decode(&call)?.as_deref(), Some(&plan));
        assert_eq!(decode(&json!({}))?, None);
        assert!(decode(&json!({"commit": {"places": ["else"]}})).is_err());
        Ok(())
    }
}
