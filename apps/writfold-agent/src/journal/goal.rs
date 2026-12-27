//! The goal's line in the journal (#1600): set, or ended and how. The
//! host's own line and no event of the engine; read at a resume, which
//! starts nothing.
use crate::goal::{Happened, How};
use serde_json::{Value, json};
use writfold_harness_view::goal::Stated;

pub(super) fn encode(happened: &Happened) -> Value {
    let said = match happened {
        Happened::Set { stated, starts } => {
            let from = if *starts { "/goal" } else { "/goal, in a turn" };
            json!({"set": {"words": stated.words, "until": stated.until, "from": from}})
        }
        Happened::Ended(How::Passed(call)) => json!({"ended": "passed", "call": call}),
        Happened::Ended(How::Said) => json!({"ended": "said"}),
        Happened::Ended(How::Dropped) => json!({"ended": "dropped"}),
    };
    json!({"goal": said})
}

pub(super) fn decode(value: &Value) -> Result<Happened, String> {
    if let Some(set) = value.get("set") {
        return Ok(Happened::Set {
            stated: Stated {
                words: super::decode::text(set, "words")?,
                until: set["until"].as_str().map(str::to_owned),
            },
            starts: set["from"] == "/goal",
        });
    }
    let how = match value["ended"].as_str() {
        Some("passed") => How::Passed(value["call"].as_u64().ok_or("a goal's call")?),
        Some("said") => How::Said,
        Some("dropped") => How::Dropped,
        _ => return Err("a goal's line says neither set nor ended".to_owned()),
    };
    Ok(Happened::Ended(how))
}
