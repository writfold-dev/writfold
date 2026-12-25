//! The released lines (#527): one journal line for every call whose result,
//! refusal or stop went to the model, carrying its call id. The manifest of
//! a child's report is folded from these lines and nothing else, and a
//! `counted` event holds the fold the manifest was made from, so replay
//! needs no counting of its own.
use serde_json::{Value, json};
use writfold_harness::event::Attach;
use writfold_harness::{
    engine::report::{How, Release, Tally},
    event::{Event, Stated},
    id::{AgentId, CallId},
    tool::Status,
};

/// The line for one release.
pub fn encode(release: &Release) -> Value {
    let how = match release.how {
        How::Result(Status::Ok) => "ok",
        How::Result(Status::Error) => "error",
        How::Result(Status::Lost) => "lost",
        How::Refused => "refused",
        How::Stopped => "stopped",
        How::Cut => "cut",
    };
    json!({"released": {"agent": release.agent.0, "call": release.call.0,
                        "kind": super::codec::kind_name(release.kind), "how": how}})
}

/// A release read back.
pub fn decode(v: &Value) -> Result<Release, String> {
    let number = |key: &str| (v[key].as_u64()).ok_or_else(|| format!("released: no {key}"));
    let agent = u32::try_from(number("agent")?).map_err(|why| why.to_string())?;
    let kind = v["kind"].as_str().ok_or("released: no kind")?;
    let how = match v["how"].as_str() {
        Some("ok") => How::Result(Status::Ok),
        Some("error") => How::Result(Status::Error),
        Some("lost") => How::Result(Status::Lost),
        Some("refused") => How::Refused,
        Some("stopped") => How::Stopped,
        Some("cut") => How::Cut,
        other => return Err(format!("released: unknown how {other:?}")),
    };
    Ok(Release {
        agent: AgentId(agent),
        call: CallId(number("call")?),
        kind: crate::script::kind(kind)?,
        how,
    })
}

/// The `counted` event's body.
pub fn tally(tally: &Tally) -> Value {
    json!({"calls": tally.calls, "reads": tally.reads, "edits": tally.edits,
           "runs": tally.runs, "refused": tally.refused, "uncertain": tally.uncertain})
}

/// A tally read back.
pub fn tally_of(v: &Value) -> Result<Tally, String> {
    let n = |key: &str| (v[key].as_u64()).ok_or_else(|| format!("counted: no {key}"));
    Ok(Tally {
        calls: n("calls")?,
        reads: n("reads")?,
        edits: n("edits")?,
        runs: n("runs")?,
        refused: n("refused")?,
        uncertain: n("uncertain")?,
    })
}

/// A usage line's body (#850); a count the provider did not report is null.
pub(super) fn usage(
    agent: u32,
    used: &writfold_harness::event::Used,
    stated: Option<&Stated>,
) -> Value {
    let mut line = json!({"agent": agent, "tokens": used.total, "input": used.input,
           "cached": used.cached, "output": used.output,
           "written": used.written, "after": used.after});
    if let Some(stated) = stated {
        line["arrived"] = stated.at.into();
        line["stated"] = super::stated::windows(stated);
    }
    line
}

/// The tokens of one.
/// A line from before the parts were kept (#850) has the total alone.
pub(super) fn used(v: &Value) -> writfold_harness::event::Used {
    writfold_harness::event::Used {
        total: v["tokens"].as_u64(),
        input: v["input"].as_u64(),
        cached: v["cached"].as_u64(),
        written: v["written"].as_u64(),
        after: v["after"].as_u64(),
        output: v["output"].as_u64(),
    }
}

/// What a prompt brought with it (#1043).
pub(super) fn attach(v: &Value) -> Result<Attach, String> {
    let list =
        |key: &str| (v[key].as_array()).ok_or_else(|| format!("an attach without its {key}"));
    Ok(Attach {
        named: Vec::new(),
        text: (v["text"].as_str())
            .ok_or("an attach without its text")?
            .to_owned(),
        reads: (list("reads")?.iter())
            .map(super::decode::wanted)
            .collect::<Result<_, _>>()?,
        unlooked: (list("unlooked")?.iter())
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or("a name is not text")?,
        places: serde_json::from_value(v["places"].clone()).map_err(|why| why.to_string())?,
    })
}

/// The lines of a response's counts and of its output items (#912).
pub(super) fn response(event: &Event) -> Value {
    match event {
        Event::ModelUsage {
            agent,
            used,
            stated,
        } => json!({"usage": usage(agent.0, used, stated.as_deref())}),
        Event::ModelItems { agent, items, mark } => {
            json!({"model_items": {"agent": agent.0, "items": items, "mark": mark}})
        }
        Event::ItemsDropped { agent, why } => {
            json!({"items_dropped": {"agent": agent.0, "why": why}})
        }
        _ => Value::Null,
    }
}

/// Either line of output items, read back.
pub(super) fn replayed(key: &str, v: &Value, agent: AgentId) -> Result<Event, String> {
    let text = |name: &str| {
        let value = v[name].as_str().map(str::to_owned);
        value.ok_or_else(|| format!("{key} without its {name}"))
    };
    if key == "items_dropped" {
        return Ok(Event::ItemsDropped {
            agent,
            why: text("why")?,
        });
    }
    let items = (v["items"].as_array())
        .ok_or("output items without a list")?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or("an output item that is not text")?;
    Ok(Event::ModelItems {
        agent,
        items,
        mark: text("mark")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness::tool::Kind;

    #[test]
    fn a_release_and_a_tally_read_back_as_written() -> Result<(), String> {
        for how in [
            How::Result(Status::Ok),
            How::Result(Status::Error),
            How::Result(Status::Lost),
            How::Refused,
            How::Stopped,
        ] {
            let release = Release {
                agent: AgentId(3),
                call: CallId(11),
                kind: Kind::Shell,
                how,
            };
            assert_eq!(decode(&encode(&release)["released"])?, release);
        }
        let counted = Tally {
            calls: 5,
            reads: 2,
            edits: 1,
            runs: 1,
            refused: 1,
            uncertain: 0,
        };
        assert_eq!(tally_of(&tally(&counted))?, counted);
        Ok(())
    }

    #[test]
    fn a_reopened_journal_counts_from_the_lines_it_holds() -> Result<(), String> {
        use writfold_harness::port::Journal;
        let dir = writfold_runtime::testdir::Dir::new("released").map_err(|e| e.to_string())?;
        let at = dir.join("released.jsonl");
        let agent = AgentId(2);
        let open = || super::super::FileJournal::open(&at).map_err(|why| why.to_string());
        let mut journal = open()?.0;
        for (call, how) in [
            (1, How::Result(Status::Ok)),
            (2, How::Refused),
            (3, How::Stopped),
            (4, How::Cut),
        ] {
            journal.released(&Release {
                agent,
                call: CallId(call),
                kind: Kind::Read,
                how,
            })?;
        }
        let before = journal.counts(agent);
        drop(journal);
        let again = open()?.0;
        assert_eq!(again.counts(agent), before);
        assert_eq!(
            (before.calls, before.reads, before.refused, before.uncertain),
            (4, 1, 1, 1)
        );
        assert_eq!(again.counts(AgentId(9)), Tally::default());
        Ok(())
    }
}
