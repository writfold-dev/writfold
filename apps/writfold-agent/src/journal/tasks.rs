//! A background task's facts in a journal line (#989).
use super::decode::{number, text};
use serde_json::{Value, json};
use writfold_core::native::task::Limits;
use writfold_harness::{
    event::{Bounds, TaskFact},
    id::CallId,
};

pub(super) fn encode(fact: &TaskFact) -> Value {
    match fact {
        TaskFact::Foreseen {
            call,
            writable,
            life_s,
        } => json!({"foreseen": {"call": call.0, "writable": writable, "life_s": life_s}}),
        TaskFact::Start {
            call,
            contained,
            ignored,
            bounds,
        } => json!({"start": {"call": call.0, "contained": contained, "ignored": ignored,
            "session": bounds.limits.session, "agent": bounds.limits.agent,
            "life_s": bounds.life_s}}),
        TaskFact::Ask { call, id, stop } => {
            json!({"ask": {"call": call.0, "id": id, "stop": stop}})
        }
        TaskFact::Heard { call, id } => json!({"heard": {"call": call.0, "id": id}}),
        TaskFact::Wake => json!({"wake": {}}),
        TaskFact::Exited {
            id,
            code,
            whole,
            ran_s,
            lines,
        } => {
            json!({"exited": {"id": id, "code": code, "whole": whole,
                "ran_s": ran_s, "lines": lines}})
        }
        TaskFact::NotStarted { id, why } => json!({"not_started": {"id": id, "why": why}}),
        TaskFact::Stop { id } => json!({"stop": {"id": id}}),
        TaskFact::Clock { id, ran_s } => json!({"clock": {"id": id, "ran_s": ran_s}}),
    }
}

fn flag(v: &Value, key: &str) -> Result<bool, String> {
    (v.get(key).and_then(Value::as_bool)).ok_or_else(|| format!("a task without {key}"))
}

fn count(v: &Value, key: &str) -> Result<usize, String> {
    usize::try_from(number(v, key)?).map_err(|why| why.to_string())
}

fn folders(v: &Value, key: &str) -> Result<Vec<String>, String> {
    (v.get(key).and_then(Value::as_array))
        .ok_or("a task line without its folders")?
        .iter()
        .map(|one| one.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "a task's folder that is not a string".to_owned())
}

fn start(v: &Value) -> Result<TaskFact, String> {
    let ignored = folders(v, "ignored")?;
    Ok(TaskFact::Start {
        call: CallId(number(v, "call")?),
        contained: flag(v, "contained")?,
        ignored,
        bounds: Bounds {
            limits: Limits {
                session: count(v, "session")?,
                agent: count(v, "agent")?,
            },
            life_s: number(v, "life_s")?,
        },
    })
}

pub(super) fn decode(v: &Value) -> Result<TaskFact, String> {
    let (key, v) = (v.as_object().and_then(|map| map.iter().next())).ok_or("an empty task line")?;
    Ok(match key.as_str() {
        "foreseen" => TaskFact::Foreseen {
            call: CallId(number(v, "call")?),
            writable: folders(v, "writable")?,
            life_s: number(v, "life_s")?,
        },
        "start" => start(v)?,
        "ask" => TaskFact::Ask {
            call: CallId(number(v, "call")?),
            id: number(v, "id")?,
            stop: flag(v, "stop")?,
        },
        "heard" => TaskFact::Heard {
            call: CallId(number(v, "call")?),
            id: number(v, "id")?,
        },
        "exited" => TaskFact::Exited {
            id: number(v, "id")?,
            code: (v.get("code").and_then(Value::as_i64))
                .and_then(|code| i32::try_from(code).ok())
                .ok_or("an exit without its code")?,
            whole: flag(v, "whole")?,
            ran_s: number(v, "ran_s")?,
            lines: number(v, "lines")?,
        },
        "wake" => TaskFact::Wake,
        "not_started" => TaskFact::NotStarted {
            id: number(v, "id")?,
            why: text(v, "why")?,
        },
        "stop" => TaskFact::Stop {
            id: number(v, "id")?,
        },
        "clock" => TaskFact::Clock {
            id: number(v, "id")?,
            ran_s: number(v, "ran_s")?,
        },
        other => return Err(format!("unknown task line {other:?}")),
    })
}
