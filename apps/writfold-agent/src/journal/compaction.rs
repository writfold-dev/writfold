//! The journal's lines for a cut of the context (#457, #854).
use super::released::{usage, used};
use serde_json::{Value, json};
use writfold_harness::{
    event::{Cut, Digest, Event, Weight},
    id::{AgentId, CutId},
};

/// The line of a compaction's event; none for any other.
pub(super) fn encode(event: &Event) -> Option<Value> {
    Some(if let Event::Compact { asked } = event {
        json!({"compact": {"asked": asked}})
    } else if let Event::Weighed { agent, weight } = event {
        let mut body = json!({"agent": agent.0, "dropped": weight.map(|w| w.dropped),
                              "keep": weight.map(|w| w.keep)});
        if let Some(w) = weight {
            if w.dropped_chars > 0 {
                body["dropped_chars"] = json!(w.dropped_chars);
            }
            if let Some(room) = w.room_left {
                body["room_left"] = json!(room);
            }
        }
        json!({"weighed": body})
    } else if let Event::Digested { agent, cut, digest } = event {
        let mut body = json!({"agent": agent.0, "text": digest.text.as_ref().ok(),
                              "none": digest.text.as_ref().err(),
                              "used": digest.used.map(|used| usage(agent.0, &used, None))});
        if cut.0 > 0 {
            body["cut"] = json!(cut.0);
        }
        json!({"digested": body})
    } else if let Event::Cut { agent, cut } = event {
        let how = match cut {
            Cut::Done {
                dropped,
                kept,
                prompts,
            } => json!({"done": {"dropped": dropped, "kept": kept, "prompts": prompts}}),
            Cut::Open => json!("open"),
            Cut::Tiny => json!("tiny"),
            Cut::Parted => json!("parted"),
            Cut::Unsupported => json!("unsupported"),
        };
        json!({"cut": {"agent": agent.0, "how": how}})
    } else {
        return None;
    })
}

fn count(v: &Value, key: &str) -> Result<usize, String> {
    v[key]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("a compaction line without {key}"))
}

/// Read one back.
pub(super) fn decode(key: &str, v: &Value, agent: AgentId) -> Result<Event, String> {
    let words = |key: &str| v[key].as_str().map(str::to_owned);
    Ok(match key {
        "compact" => Event::Compact {
            asked: words("asked"),
        },
        "weighed" => Event::Weighed {
            agent,
            weight: match v["dropped"].is_null() {
                true => None,
                false => Some(Weight {
                    dropped: count(v, "dropped")?,
                    keep: count(v, "keep")?,
                    dropped_chars: count(v, "dropped_chars").unwrap_or(0),
                    room_left: count(v, "room_left").ok(),
                }),
            },
        },
        "digested" => Event::Digested {
            agent,
            cut: CutId(v["cut"].as_u64().unwrap_or(0)),
            digest: Digest {
                text: match (words("text"), words("none")) {
                    (Some(text), _) => Ok(text),
                    (None, Some(why)) => Err(why),
                    (None, None) => return Err("a summary line without either".to_owned()),
                },
                used: (!v["used"].is_null()).then(|| used(&v["used"])),
            },
        },
        _ => Event::Cut {
            agent,
            cut: cut(&v["how"])?,
        },
    })
}

fn cut(v: &Value) -> Result<Cut, String> {
    match v.as_str() {
        Some("open") => Ok(Cut::Open),
        Some("tiny") => Ok(Cut::Tiny),
        Some("parted") => Ok(Cut::Parted),
        Some("unsupported") => Ok(Cut::Unsupported),
        Some(word) => Err(format!("an unknown cut {word:?}")),
        None => Ok(Cut::Done {
            dropped: count(&v["done"], "dropped")?,
            kept: count(&v["done"], "kept")?,
            // A line from before it was counted (#854).
            prompts: count(&v["done"], "prompts").unwrap_or(0),
        }),
    }
}
