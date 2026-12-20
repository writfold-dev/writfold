//! What a ledger line answers for a scoped stop rule (#754, RFC
//! 2026-12-19-stop-scope): the `admit` line a `pre-tool-use` site writes
//! before a call it lets through, and the same keys on a `post-tool` line.
//! The line holds no command text and no path, only whose call it was, where
//! the rules were in view, and per rule (by ID and scope digest) whether the
//! rule's keys `takes` the call, leave it `apart`, or are a `doubt`.
use serde_json::{Map, Value, json};

/// One rule's answer on one line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Answer {
    pub rule: String,
    pub digest: String,
    pub said: String,
}

/// A line of the ledger as the stop reads it: a call's `admit` or
/// `post-tool` line (a cut line is no call).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScopeLine {
    pub admit: bool,
    pub actor: String,
    /// The actor that started this one; `None` for the main agent, and for
    /// an actor the host did not place.
    pub started_by: Option<String>,
    pub call: Option<String>,
    /// The repositories' rule directories in view of the call; `None` when
    /// the line says nothing of where it was written.
    pub guards: Option<Vec<String>>,
    /// `None`: the line has no `stop_scope` at all.
    pub answers: Option<Vec<Answer>>,
    /// What the call was, for a refusal: `write (Edit) in api, by builder`.
    pub what: String,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::to_owned)
}

fn answers(v: &Value) -> Option<Vec<Answer>> {
    let map = v["stop_scope"].as_object()?;
    Some(
        map.iter()
            .filter_map(|(rule, pair)| {
                let pair = pair.as_array()?;
                Some(Answer {
                    rule: rule.clone(),
                    digest: pair.first()?.as_str()?.to_owned(),
                    said: pair.get(1)?.as_str()?.to_owned(),
                })
            })
            .collect(),
    )
}

fn what(v: &Value) -> String {
    let kind = match v["kind"].as_str() {
        Some("file.write") => "write",
        Some("file.read") => "read",
        Some(other) => other,
        None => "call",
    };
    let mut out = kind.to_owned();
    if let Some(tool) = v["tool"].as_str().filter(|t| !t.is_empty()) {
        out.push_str(&format!(" ({tool})"));
    }
    if let Some(repo) = v["repo"].as_str().filter(|r| !r.is_empty()) {
        out.push_str(&format!(" in {repo}"));
    }
    if let Some(by) = v["actor_type"].as_str().filter(|t| !t.is_empty()) {
        out.push_str(&format!(", by {by}"));
    }
    out
}

/// The scope line a parsed ledger line is, when it is a call's.
pub fn line(v: &Value) -> Option<ScopeLine> {
    if v["schema"] != super::ledger::SCHEMA {
        return None;
    }
    let admit = match v["event"].as_str()? {
        "admit" => true,
        "post-tool" => false,
        _ => return None,
    };
    Some(ScopeLine {
        admit,
        actor: text(v, "actor").unwrap_or_default(),
        started_by: text(v, "started_by"),
        call: text(v, "call").filter(|c| !c.is_empty()),
        guards: v["guards"].as_array().map(|g| {
            g.iter()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect()
        }),
        answers: answers(v),
        what: what(v),
    })
}

/// Whether a parsed line is an `admit` line (it is no `Line` of the saw
/// reader and no reason for the ledger to be partial).
pub fn is_admit(v: &Value) -> bool {
    v["schema"] == super::ledger::SCHEMA && v["event"] == "admit"
}

/// The `stop_scope` and `guards` keys of a line.
pub fn keys(rules: &[(String, String, &str)], guards: &[String]) -> Map<String, Value> {
    let mut stop = Map::new();
    for (id, digest, said) in rules {
        stop.insert(id.clone(), json!([digest, said]));
    }
    let mut out = Map::new();
    out.insert("stop_scope".into(), Value::Object(stop));
    out.insert("guards".into(), json!(guards));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_admit_line_reads_back_what_the_keys_wrote() -> Result<(), String> {
        let mut v = json!({"schema": super::super::ledger::SCHEMA, "event": "admit",
            "actor": "a1", "started_by": "main", "call": "toolu_1", "kind": "file.write",
            "tool": "Edit", "repo": "api", "actor_type": "builder"});
        let keys = keys(&[("r".into(), "ab".into(), "takes")], &["/g".into()]);
        for (k, x) in keys {
            v[k] = x;
        }
        let read = line(&v).ok_or("not a scope line")?;
        assert!(read.admit && read.started_by.as_deref() == Some("main"));
        assert_eq!(read.guards, Some(vec!["/g".to_owned()]));
        assert_eq!(read.what, "write (Edit) in api, by builder");
        let a = read.answers.ok_or("no answers")?;
        assert_eq!((a[0].rule.as_str(), a[0].said.as_str()), ("r", "takes"));
        assert!(is_admit(&v));
        assert!(line(&json!({"schema": super::super::ledger::SCHEMA, "event": "cut"})).is_none());
        Ok(())
    }
}
