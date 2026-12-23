//! A background task's facts in a journal line (#989).
use super::decode::{agent, number};
use serde_json::{Value, json};
use writfold_core::native::run::Reach;
use writfold_harness::{event::TaskFact, id::CallId};

pub(super) fn encode(fact: &TaskFact) -> Value {
    match fact {
        TaskFact::Start {
            call,
            contained,
            reach,
            approved,
            writes_named,
            ignored,
        } => json!({"start": {"call": call.0, "contained": contained,
            "write": reach.write, "network": reach.network, "folders": reach.folders,
            "outside": reach.outside, "approved": approved,
            "writes_named": writes_named, "ignored": ignored}}),
        TaskFact::Exited { id, code, whole } => {
            json!({"exited": {"id": id, "code": code, "whole": whole}})
        }
        TaskFact::Stop { id, by } => json!({"stop": {"id": id, "by": by.map(|agent| agent.0)}}),
        TaskFact::Clock { id, ran_s } => json!({"clock": {"id": id, "ran_s": ran_s}}),
    }
}

fn flag(v: &Value, key: &str) -> Result<bool, String> {
    (v.get(key).and_then(Value::as_bool)).ok_or_else(|| format!("a task without {key}"))
}

fn start(v: &Value) -> Result<TaskFact, String> {
    let ignored = (v.get("ignored").and_then(Value::as_array))
        .ok_or("a task start without its folders")?
        .iter()
        .map(|one| one.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or("a task's folder that is not a string")?;
    Ok(TaskFact::Start {
        call: CallId(number(v, "call")?),
        contained: flag(v, "contained")?,
        reach: Reach {
            write: flag(v, "write")?,
            network: flag(v, "network")?,
            folders: flag(v, "folders")?,
            outside: flag(v, "outside")?,
        },
        approved: flag(v, "approved")?,
        writes_named: flag(v, "writes_named")?,
        ignored,
    })
}

pub(super) fn decode(v: &Value) -> Result<TaskFact, String> {
    let (key, v) = (v.as_object().and_then(|map| map.iter().next())).ok_or("an empty task line")?;
    Ok(match key.as_str() {
        "start" => start(v)?,
        "exited" => TaskFact::Exited {
            id: number(v, "id")?,
            code: (v.get("code").and_then(Value::as_i64))
                .and_then(|code| i32::try_from(code).ok())
                .ok_or("an exit without its code")?,
            whole: flag(v, "whole")?,
        },
        "stop" => TaskFact::Stop {
            id: number(v, "id")?,
            by: match v.get("by") {
                Some(Value::Null) => None,
                _ => Some(agent(v, "by")?),
            },
        },
        "clock" => TaskFact::Clock {
            id: number(v, "id")?,
            ran_s: number(v, "ran_s")?,
        },
        other => return Err(format!("unknown task line {other:?}")),
    })
}
