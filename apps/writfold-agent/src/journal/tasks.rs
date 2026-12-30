//! Journal JSON codec for `Event::Task(TaskEvent)` (#989).
//! Zero lines are written when no background task starts.
use serde_json::{Value, json};
use writfold_core::native::task::{How, Sitting, Stopper};
use writfold_harness::{
    event::{Event, TaskConfig, TaskEvent},
    id::AgentId,
};

fn stopper_json(by: Stopper) -> Value {
    match by {
        Stopper::Operator => json!({"kind": "operator"}),
        Stopper::Agent(n) => json!({"kind": "agent", "id": n}),
    }
}

fn stopper_parse(v: &Value) -> Result<Stopper, String> {
    match v["kind"].as_str() {
        Some("operator") => Ok(Stopper::Operator),
        Some("agent") => Ok(Stopper::Agent(
            v["id"].as_u64().ok_or("task stopper missing id")?,
        )),
        other => Err(format!("unknown task stopper {other:?}")),
    }
}

fn how_json(how: How) -> Value {
    match how {
        How::Exit { code, whole } => json!({"kind": "exit", "code": code, "whole": whole}),
        How::Stopped(by) => json!({"kind": "stopped", "by": stopper_json(by)}),
        How::OwnerEnded => json!({"kind": "owner_ended"}),
        How::SessionEnded => json!({"kind": "session_ended"}),
        How::Limit => json!({"kind": "limit"}),
        How::Lost => json!({"kind": "lost"}),
        How::NotStarted => json!({"kind": "not_started"}),
    }
}

fn how_parse(v: &Value) -> Result<How, String> {
    match v["kind"].as_str() {
        Some("exit") => Ok(How::Exit {
            code: i32::try_from(v["code"].as_i64().ok_or("task exit missing code")?)
                .map_err(|_| "task exit code out of range".to_owned())?,
            whole: v["whole"].as_bool().unwrap_or(true),
        }),
        Some("stopped") => Ok(How::Stopped(stopper_parse(&v["by"])?)),
        Some("owner_ended") => Ok(How::OwnerEnded),
        Some("session_ended") => Ok(How::SessionEnded),
        Some("limit") => Ok(How::Limit),
        Some("lost") => Ok(How::Lost),
        Some("not_started") => Ok(How::NotStarted),
        other => Err(format!("unknown task end {other:?}")),
    }
}

fn sitting_str(s: Sitting) -> &'static str {
    match s {
        Sitting::Terminal => "terminal",
        Sitting::Driven => "driven",
        Sitting::Headless => "headless",
    }
}

fn sitting_parse(s: Option<&str>) -> Sitting {
    match s {
        Some("driven") => Sitting::Driven,
        Some("headless") => Sitting::Headless,
        _ => Sitting::Terminal,
    }
}

pub(super) fn encode(ev: &TaskEvent) -> Value {
    match ev {
        TaskEvent::Configure(cfg) => json!({
            "kind": "configure",
            "on": cfg.on,
            "session": cfg.session,
            "agent": cfg.agent,
            "hours": cfg.hours,
            "wake": cfg.wake,
            "wakes": cfg.wakes,
            "sitting": sitting_str(cfg.sitting),
        }),
        TaskEvent::Start {
            id,
            owner,
            command,
            why,
            marked,
            attended,
            started_ms,
        } => json!({
            "kind": "start",
            "id": id,
            "owner": owner.0,
            "command": command,
            "why": why,
            "marked": marked,
            "attended": attended,
            "started_ms": started_ms,
        }),
        TaskEvent::Output {
            id,
            lines,
            last_line,
        } => json!({"kind": "output", "id": id, "lines": lines, "last_line": last_line}),
        TaskEvent::End { id, how, ended_ms } => {
            json!({"kind": "end", "id": id, "how": how_json(*how), "ended_ms": ended_ms})
        }
        TaskEvent::Stop { id, by } => json!({"kind": "stop", "id": id, "by": stopper_json(*by)}),
        TaskEvent::Clock { id, ran, limit } => {
            json!({"kind": "clock", "id": id, "ran": ran, "limit": limit})
        }
        TaskEvent::NotStarted { id } => json!({"kind": "not_started", "id": id}),
        TaskEvent::Noted { id, reader } => json!({"kind": "noted", "id": id, "reader": reader.0}),
        TaskEvent::Wake => json!({"kind": "wake"}),
        TaskEvent::Typing(active) => json!({"kind": "typing", "active": active}),
        TaskEvent::OutsideWakes(enabled) => json!({"kind": "outside_wakes", "enabled": enabled}),
    }
}

pub(super) fn decode(v: &Value) -> Result<Event, String> {
    let ev = match v["kind"].as_str() {
        Some("configure") => TaskEvent::Configure(TaskConfig {
            on: v["on"].as_bool().unwrap_or(false),
            session: usize::try_from(v["session"].as_u64().unwrap_or(4)).unwrap_or(4),
            agent: usize::try_from(v["agent"].as_u64().unwrap_or(2)).unwrap_or(2),
            hours: v["hours"].as_u64().unwrap_or(8),
            wake: v["wake"].as_bool().unwrap_or(true),
            wakes: u32::try_from(v["wakes"].as_u64().unwrap_or(3)).unwrap_or(3),
            sitting: sitting_parse(v["sitting"].as_str()),
        }),
        Some("start") => TaskEvent::Start {
            id: v["id"].as_u64().ok_or("task start missing id")?,
            owner: AgentId(u32::try_from(v["owner"].as_u64().unwrap_or(0)).unwrap_or(0)),
            command: v["command"].as_str().unwrap_or_default().to_owned(),
            why: v["why"].as_str().unwrap_or_default().to_owned(),
            marked: v["marked"].as_bool().unwrap_or(false),
            attended: v["attended"].as_bool().unwrap_or(true),
            started_ms: v["started_ms"].as_u64().unwrap_or(0),
        },
        Some("output") => TaskEvent::Output {
            id: v["id"].as_u64().ok_or("task output missing id")?,
            lines: v["lines"].as_u64().unwrap_or(0),
            last_line: v["last_line"].as_str().unwrap_or_default().to_owned(),
        },
        Some("end") => TaskEvent::End {
            id: v["id"].as_u64().ok_or("task end missing id")?,
            how: how_parse(&v["how"])?,
            ended_ms: v["ended_ms"].as_u64().unwrap_or(0),
        },
        Some("stop") => TaskEvent::Stop {
            id: v["id"].as_u64().ok_or("task stop missing id")?,
            by: stopper_parse(&v["by"])?,
        },
        Some("clock") => TaskEvent::Clock {
            id: v["id"].as_u64().ok_or("task clock missing id")?,
            ran: v["ran"].as_u64().unwrap_or(0),
            limit: v["limit"].as_u64().unwrap_or(0),
        },
        Some("not_started") => TaskEvent::NotStarted {
            id: v["id"].as_u64().ok_or("task not_started missing id")?,
        },
        Some("noted") => TaskEvent::Noted {
            id: v["id"].as_u64().ok_or("task noted missing id")?,
            reader: AgentId(u32::try_from(v["reader"].as_u64().unwrap_or(0)).unwrap_or(0)),
        },
        Some("wake") => TaskEvent::Wake,
        Some("typing") => TaskEvent::Typing(v["active"].as_bool().unwrap_or(false)),
        Some("outside_wakes") => TaskEvent::OutsideWakes(v["enabled"].as_bool().unwrap_or(false)),
        other => return Err(format!("unknown task event {other:?}")),
    };
    Ok(Event::Task(ev))
}
