//! What is asked of the work folders (#1293) in the journal, and what the
//! host found about a folder.
use serde_json::{Value, json};
use writfold_harness::event::{WorkAsk, WorkBy, WorkPlace};

pub(super) fn place(found: WorkPlace) -> Value {
    json!({"holds_home": found.holds_home, "holds_tree": found.holds_tree,
        "sign_in": found.sign_in, "tool_root": found.tool_root,
        "reserved": found.reserved, "unlooked": found.unlooked})
}

/// A place as written; none of it where a journal is from before them, which
/// is a folder that may never be one.
pub(super) fn found(value: Option<&Value>) -> Result<WorkPlace, String> {
    let Some(value) = value else {
        return Ok(WorkPlace {
            holds_home: true,
            holds_tree: true,
            sign_in: true,
            tool_root: true,
            reserved: true,
            unlooked: true,
        });
    };
    let said = |key: &str| {
        (value.get(key).and_then(Value::as_bool)).ok_or_else(|| format!("a folder's {key}"))
    };
    Ok(WorkPlace {
        holds_home: said("holds_home")?,
        holds_tree: said("holds_tree")?,
        sign_in: said("sign_in")?,
        tool_root: said("tool_root")?,
        reserved: said("reserved")?,
        unlooked: said("unlooked")?,
    })
}

fn by_name(by: WorkBy) -> &'static str {
    match by {
        WorkBy::Flag => "flag",
        WorkBy::Typed => "typed",
        WorkBy::Box => "box",
        WorkBy::Project => "project",
        WorkBy::Call => "call",
    }
}

fn by_of(name: Option<&str>) -> Result<WorkBy, String> {
    match name {
        Some("flag") => Ok(WorkBy::Flag),
        Some("typed") => Ok(WorkBy::Typed),
        Some("box") => Ok(WorkBy::Box),
        Some("project") => Ok(WorkBy::Project),
        Some("call") => Ok(WorkBy::Call),
        other => Err(format!("unknown giver of a work folder {other:?}")),
    }
}

pub(super) fn encode(ask: &WorkAsk) -> Value {
    match ask {
        WorkAsk::Add {
            path,
            place: found,
            by,
        } => json!({"add": path, "place": place(*found), "by": by_name(*by)}),
        WorkAsk::Kept {
            tree,
            session_tree,
            path,
            place: found,
            write,
        } => json!({
            "kept": path,
            "tree": tree,
            "session_tree": session_tree,
            "place": place(*found),
            "write": write,
        }),
        WorkAsk::Drop { id } => json!({"drop": id}),
        WorkAsk::Gone { path } => json!({"gone": path}),
        WorkAsk::List => json!({"list": true}),
    }
}

pub(super) fn decode(value: &Value) -> Result<WorkAsk, String> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    if let Some(path) = text("add") {
        return Ok(WorkAsk::Add {
            path: path.to_owned(),
            place: found(value.get("place"))?,
            by: by_of(text("by"))?,
        });
    }
    if let Some(path) = text("kept") {
        let tree = text("tree").ok_or("a kept folder's tree")?.to_owned();
        let session_tree = text("session_tree")
            .ok_or("a kept folder's session_tree")?
            .to_owned();
        let write = value
            .get("write")
            .and_then(Value::as_bool)
            .ok_or("a kept folder's write")?;
        return Ok(WorkAsk::Kept {
            tree,
            session_tree,
            path: path.to_owned(),
            place: found(value.get("place"))?,
            write,
        });
    }
    if let Some(id) = value.get("drop").and_then(Value::as_u64) {
        return Ok(WorkAsk::Drop { id });
    }
    if let Some(path) = text("gone") {
        return Ok(WorkAsk::Gone {
            path: path.to_owned(),
        });
    }
    match value.get("list") {
        Some(_) => Ok(WorkAsk::List),
        None => Err("a work entry that asks nothing".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_ask_reads_back() {
        let place = WorkPlace {
            holds_home: false,
            holds_tree: false,
            sign_in: true,
            tool_root: false,
            reserved: false,
            unlooked: false,
        };
        let add = |by| WorkAsk::Add {
            path: "/r/docs".into(),
            place,
            by,
        };
        let asks = [
            add(WorkBy::Flag),
            add(WorkBy::Typed),
            add(WorkBy::Box),
            add(WorkBy::Project),
            add(WorkBy::Call),
            WorkAsk::Drop { id: 3 },
            WorkAsk::Gone {
                path: "/r/docs".into(),
            },
            WorkAsk::List,
        ];
        for ask in asks {
            assert_eq!(decode(&encode(&ask)), Ok(ask));
        }
        assert!(decode(&json!({})).is_err());
        assert!(found(Some(&json!({"sign_in": true}))).is_err());
    }
}
