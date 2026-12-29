//! The goal's line in the journal (#1600, #1602, #1603, #1652): set, more,
//! synced remaining requests, or ended and how.
use crate::goal::{Happened, How};
use serde_json::{Value, json};
use writfold_harness_view::goal::{Check, PlanSnap, Stated};

fn encode_check(check: &Check) -> Value {
    match check {
        Check::Words => json!("words"),
        Check::Command(cmd) => json!({"command": cmd}),
        Check::Gate(id) => json!({"gate": id}),
        Check::Gates => json!("gates"),
        Check::Plan => json!("plan"),
    }
}

fn decode_check(set: &Value, until: Option<&str>) -> Check {
    match set.get("check") {
        Some(Value::String(s)) if s == "gates" => Check::Gates,
        Some(Value::String(s)) if s == "plan" => Check::Plan,
        Some(Value::Object(m)) => {
            if let Some(cmd) = m.get("command").and_then(Value::as_str) {
                Check::Command(cmd.to_owned())
            } else if let Some(id) = m.get("gate").and_then(Value::as_str) {
                Check::Gate(id.to_owned())
            } else {
                Check::Words
            }
        }
        _ => match until {
            Some(cmd) => Check::Command(cmd.to_owned()),
            None => Check::Words,
        },
    }
}

fn encode_snap(snap: &PlanSnap) -> Value {
    json!({
        "run": snap.run,
        "ids": snap.ids,
        "opens": snap.opens,
        "bare": snap.bare,
    })
}

fn decode_snap(v: &Value) -> Option<PlanSnap> {
    let run = v["run"].as_str()?.to_owned();
    let ids = v["ids"]
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    let opens = usize::try_from(v["opens"].as_u64()?).ok()?;
    let bare = v["bare"]
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    Some(PlanSnap {
        run,
        ids,
        opens,
        bare,
    })
}

pub(super) fn encode(happened: &Happened) -> Value {
    let said = match happened {
        Happened::Set { stated, starts } => {
            let from = if *starts { "/goal" } else { "/goal, in a turn" };
            let mut obj = json!({
                "words": stated.words,
                "until": stated.until,
                "check": encode_check(&stated.effective_check()),
                "requests": stated.requests,
                "stops": stated.stops,
                "run": stated.run,
                "approved_at": stated.approved_at,
                "from": from,
            });
            if let Some(snap) = &stated.plan_snap {
                obj["plan_snap"] = encode_snap(snap);
            }
            json!({"set": obj})
        }
        Happened::More(n) => json!({"more": n}),
        Happened::Left(n) => json!({"left": n}),
        Happened::Ended(How::Passed(call)) => json!({"ended": "passed", "call": call}),
        Happened::Ended(How::Gates(detail)) => json!({"ended": "gates", "detail": detail}),
        Happened::Ended(How::Plan(detail)) => json!({"ended": "plan", "detail": detail}),
        Happened::Ended(How::Said) => json!({"ended": "said"}),
        Happened::Ended(How::Dropped) => json!({"ended": "dropped"}),
    };
    json!({"goal": said})
}

pub(super) fn decode(value: &Value) -> Result<Happened, String> {
    if let Some(set) = value.get("set") {
        let until = set["until"].as_str().map(str::to_owned);
        let check = decode_check(set, until.as_deref());
        return Ok(Happened::Set {
            stated: Stated {
                words: super::decode::text(set, "words")?,
                until,
                check,
                requests: set["requests"].as_u64().unwrap_or(0),
                stops: set["stops"].as_u64().unwrap_or(0),
                run: set["run"].as_str().map(str::to_owned),
                approved_at: set["approved_at"].as_i64().unwrap_or(0),
                plan_snap: set.get("plan_snap").and_then(decode_snap),
            },
            starts: set["from"] == "/goal",
        });
    }
    if let Some(n) = value.get("more").and_then(Value::as_u64) {
        return Ok(Happened::More(n));
    }
    if let Some(n) = value.get("left").and_then(Value::as_u64) {
        return Ok(Happened::Left(n));
    }
    let how = match value["ended"].as_str() {
        Some("passed") => How::Passed(value["call"].as_u64().ok_or("a goal's call")?),
        Some("gates") => How::Gates(value["detail"].as_str().unwrap_or_default().to_owned()),
        Some("plan") => How::Plan(value["detail"].as_str().unwrap_or_default().to_owned()),
        Some("said") => How::Said,
        Some("dropped") => How::Dropped,
        _ => return Err("a goal's line says neither set nor ended".to_owned()),
    };
    Ok(Happened::Ended(how))
}
