//! A commit as it was planned (#853) in the journal, beside the call.
use serde_json::{Value, json};
use writfold_core::native::commit::Place;
use writfold_harness::event::{
    NewTree, PlannedCommit, PlannedForward, PlannedProposal, PlannedProposalFile, PlannedPush,
};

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
    let made = plan.made.as_ref().map(|made| {
        json!({"repository": made.repository, "path": made.path, "base": made.base,
               "place": super::work::place(made.place)})
    });
    let push = plan.push.as_ref().map(|p| {
        json!({"remote": p.remote, "url": p.url, "branch": p.branch, "tip": p.tip,
               "branch_exists": p.branch_exists, "remote_exists": p.remote_exists,
               "commits": p.commits})
    });
    let forward = plan.forward.as_ref().map(|f| {
        json!({"folder": f.folder, "branch": f.branch, "from": f.from, "to": f.to,
               "target": f.target, "commits": f.commits})
    });
    let proposal = plan.proposal.as_ref().map(|p| {
        let files: Vec<Value> = p
            .files
            .iter()
            .map(|f| json!({"path": f.path, "places": f.places}))
            .collect();
        json!({"id": p.id, "why": p.why, "looks": p.looks, "total_places": p.total_places,
               "files": files, "diff": p.diff})
    });
    map.insert(
        "commit".into(),
        json!({"folder": plan.folder, "branch": plan.branch, "fresh": plan.fresh, "parent": plan.parent,
               "places": places, "files": plan.files, "hooks": plan.hooks,
               "barred": plan.barred, "made": made, "push": push, "forward": forward,
               "proposal": proposal}),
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
        made: value
            .get("made")
            .filter(|made| !made.is_null())
            .map(new_tree)
            .transpose()?,
        push: value
            .get("push")
            .filter(|p| !p.is_null())
            .map(planned_push)
            .transpose()?,
        forward: value
            .get("forward")
            .filter(|f| !f.is_null())
            .map(planned_forward)
            .transpose()?,
        proposal: value
            .get("proposal")
            .filter(|p| !p.is_null())
            .map(planned_proposal)
            .transpose()?,
    }))
}

fn new_tree(value: &Value) -> Result<NewTree, String> {
    let text = |key: &str| {
        (value.get(key).and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| format!("a planned worktree's {key}"))
    };
    Ok(NewTree {
        repository: text("repository")?,
        path: text("path")?,
        base: text("base")?,
        place: super::work::found(value.get("place"))?,
    })
}

fn planned_push(value: &Value) -> Result<PlannedPush, String> {
    let text = |key: &str| {
        (value.get(key).and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| format!("a planned push's {key}"))
    };
    let flag = |key: &str| {
        (value.get(key).and_then(Value::as_bool)).ok_or_else(|| format!("a planned push's {key}"))
    };
    let commits: Vec<(String, String)> =
        serde_json::from_value(value.get("commits").cloned().unwrap_or_else(|| json!([])))
            .map_err(|why| format!("a planned push's commits: {why}"))?;
    Ok(PlannedPush {
        remote: text("remote")?,
        url: text("url")?,
        branch: text("branch")?,
        tip: text("tip")?,
        branch_exists: flag("branch_exists")?,
        remote_exists: flag("remote_exists")?,
        commits,
    })
}

fn planned_forward(value: &Value) -> Result<PlannedForward, String> {
    let text = |key: &str| {
        (value.get(key).and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| format!("a planned forward's {key}"))
    };
    let commits: Vec<(String, String)> =
        serde_json::from_value(value.get("commits").cloned().unwrap_or_else(|| json!([])))
            .map_err(|why| format!("a planned forward's commits: {why}"))?;
    Ok(PlannedForward {
        folder: text("folder")?,
        branch: text("branch")?,
        from: text("from")?,
        to: text("to")?,
        target: text("target")?,
        commits,
    })
}

fn planned_proposal(value: &Value) -> Result<PlannedProposal, String> {
    let text = |key: &str| {
        (value.get(key).and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| format!("a planned proposal's {key}"))
    };
    let usize_v = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| format!("a planned proposal's {key}"))
    };
    let why: Option<String> =
        serde_json::from_value(value.get("why").cloned().unwrap_or(Value::Null))
            .map_err(|why| format!("a planned proposal's why: {why}"))?;
    let diff: Vec<String> =
        serde_json::from_value(value.get("diff").cloned().unwrap_or_else(|| json!([])))
            .map_err(|why| format!("a planned proposal's diff: {why}"))?;
    let raw_files = value
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| "a planned proposal's files".to_owned())?;
    let mut files = Vec::with_capacity(raw_files.len());
    for item in raw_files {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "a planned proposal file's path".to_owned())?
            .to_owned();
        let places = item
            .get("places")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| "a planned proposal file's places".to_owned())?;
        files.push(PlannedProposalFile { path, places });
    }
    Ok(PlannedProposal {
        id: text("id")?,
        why,
        looks: usize_v("looks")?,
        total_places: usize_v("total_places")?,
        files,
        diff,
    })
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
            made: Some(NewTree {
                repository: "/r/docs".into(),
                path: "/r/docs-x".into(),
                base: "HEAD".into(),
                place: writfold_harness::event::WorkPlace {
                    holds_home: false,
                    holds_tree: false,
                    sign_in: false,
                    tool_root: false,
                    reserved: false,
                    unlooked: false,
                },
            }),
            push: Some(PlannedPush {
                remote: "origin".into(),
                url: "https://***@example.com/repo.git".into(),
                branch: "fix/x".into(),
                tip: "0123456789abcdef".into(),
                branch_exists: true,
                remote_exists: true,
                commits: vec![("0123456".into(), "subject".into())],
            }),
            forward: Some(PlannedForward {
                folder: "/r/docs-x".into(),
                branch: "fix/x".into(),
                from: "aaaaaaa".into(),
                to: "bbbbbbb".into(),
                target: "main".into(),
                commits: vec![("bbbbbbb".into(), "advance".into())],
            }),
            proposal: None,
        };
        let mut call = json!({});
        encode(Some(&plan), &mut call);
        assert_eq!(decode(&call)?.as_deref(), Some(&plan));
        assert_eq!(decode(&json!({}))?, None);
        assert!(decode(&json!({"commit": {"places": ["else"]}})).is_err());
        Ok(())
    }
}
