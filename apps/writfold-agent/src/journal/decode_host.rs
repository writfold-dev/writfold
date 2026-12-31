//! Host-written top-level journal line decoding and profile decoding helpers
//! split from `journal::decode` to stay within module budgets.
use super::decode::{Line, agent, number, optional, text};
use serde_json::Value;
use writfold_harness::{id::CallId, tool::ResultClass};

pub(super) fn decode_host_line(
    value: &Value,
) -> Result<Option<(Line, Option<ResultClass>)>, String> {
    if let Some(intent) = value.get("intent") {
        return Ok(Some((
            Line::Intent {
                call: CallId(number(intent, "call")?),
                agent: agent(intent, "agent")?,
                tool: text(intent, "tool")?,
                subject: text(intent, "subject")?,
                args: optional(intent, "args").unwrap_or_default(),
                held: (intent["held"].as_array().into_iter().flatten())
                    .filter_map(|right| right.as_str().map(str::to_owned))
                    .collect(),
            },
            None,
        )));
    }
    if let Some(done) = value.get("reconciled") {
        return Ok(Some((
            Line::Reconciled {
                call: CallId(number(done, "call")?),
                receipt: text(done, "receipt")?,
            },
            None,
        )));
    }
    if let Some(done) = value.get("abandoned") {
        return Ok(Some((
            Line::Abandoned {
                call: CallId(number(done, "call")?),
            },
            None,
        )));
    }
    if let Some(done) = value.get("cleared") {
        text(done, "by")?;
        return Ok(Some((
            Line::Cleared {
                call: CallId(number(done, "call")?),
            },
            None,
        )));
    }
    if let Some(released) = value.get("released") {
        return super::released::decode(released).map(|r| Some((Line::Released(r), None)));
    }
    if let Some(report) = value.get("report") {
        return super::reporting::decode(report).map(|r| Some((Line::Report(r), None)));
    }
    if let Some(allowance) = value.get("out_of_requests") {
        let allowance = allowance.as_u64().ok_or("out_of_requests has no number")?;
        return Ok(Some((Line::OutOfRequests(allowance), None)));
    }
    decode_host_more(value)
}

fn decode_host_more(value: &Value) -> Result<Option<(Line, Option<ResultClass>)>, String> {
    if let Some(goal) = value.get("goal") {
        return super::goal::decode(goal).map(|g| Some((Line::Goal(g), None)));
    }
    if let Some(stood) = value.get("stood") {
        return super::Stood::decode(stood).map(|s| Some((Line::Stood(s), None)));
    }
    if let Some(given) = value.get("given") {
        let decoded = super::given::decode(given)?;
        let class = decoded.class;
        return Ok(Some((Line::Given(decoded), class)));
    }
    if let Some(open) = value.get("change_open") {
        return super::change::decode_open(open).map(|c| Some((Line::ChangeOpen(c), None)));
    }
    if let Some(closed) = value.get("change_closed") {
        return super::change::decode_closed(closed)
            .map(|call| Some((Line::ChangeClosed { call }, None)));
    }
    if let Some(fate) = value.get("fate") {
        return super::fate::decode(fate).map(|f| Some((Line::Fate(f), None)));
    }
    if let Some(asked) = value.get("asked") {
        let (request, agent, call, right) = super::outcome::decode_asked(asked)?;
        return Ok(Some((
            Line::Asked {
                request,
                agent,
                call,
                right,
            },
            None,
        )));
    }
    if let Some(sent) = value.get("picture_sent") {
        return super::picture::decode_sent(sent).map(|s| Some((Line::PictureSent(s), None)));
    }
    if let Some(settled) = value.get("picture_settled") {
        return super::picture::decode_settled(settled)
            .map(|s| Some((Line::PictureSettled(s), None)));
    }
    if let Some(left) = value.get("picture_left") {
        return super::picture::decode_left(left).map(|l| Some((Line::PictureLeft(l), None)));
    }
    if let Some(withheld) = value.get("text_withheld") {
        return super::withhold::decode(withheld).map(|w| Some((Line::TextWithheld(w), None)));
    }
    if let Some(look) = value.get("compose_look") {
        return super::compose::decode(look).map(|c| Some((Line::ComposeLook(c), None)));
    }
    if let Some(ext) = value.get("external") {
        return super::external::decode(ext).map(|e| Some((Line::External(e), None)));
    }
    Ok(None)
}

fn asked_acts(v: &Value) -> Result<Option<Vec<writfold_core::native::authority::Act>>, String> {
    let Some(list) = v.as_array() else {
        return Ok(None);
    };
    let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    writfold_harness::profile::acts_named(names.iter().copied())
        .filter(|_| names.len() == list.len())
        .map(Some)
        .ok_or_else(|| "profile: an askable effect that does not exist".to_owned())
}

pub(super) fn profiles(v: &Value) -> Result<Vec<writfold_harness::profile::Profile>, String> {
    let list = v.as_array().ok_or("profiles: not a list")?;
    list.iter()
        .map(|item| {
            let names = item["asks"].as_array().ok_or("profile: no asks")?;
            let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
            let rows = item["rows"].as_array().ok_or("profile: no rows")?;
            let rows = rows
                .iter()
                .map(|row| match (row[0].as_str(), row[1].as_str()) {
                    (Some(source), Some(text)) => Ok((source.to_owned(), text.to_owned())),
                    _ => Err("profile: a row is not two strings".to_owned()),
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(writfold_harness::profile::Profile {
                id: text(item, "id")?,
                asks: writfold_harness::profile::acts_named(names.iter().copied())
                    .filter(|_| names.len() == item["asks"].as_array().map_or(0, Vec::len))
                    .ok_or("profile: an effect that does not exist")?,
                fuel: item["fuel"].as_u64(),
                own: item["own"].as_bool().ok_or("profile: no own")?,
                askable: asked_acts(&item["askable"])?,
                model: item["model"].as_str().map(str::to_owned),
                effort: item["effort"].as_str().map(str::to_owned),
                rows: rows.into(),
            })
        })
        .collect()
}

pub(super) fn decode_paste_blocks(
    v: &Value,
) -> Result<Vec<writfold_harness::event::PasteBlock>, String> {
    let Some(arr) = v.get("blocks") else {
        return Ok(Vec::new());
    };
    let arr = arr.as_array().ok_or("prompt blocks is not an array")?;
    arr.iter()
        .map(|item| {
            let from = usize::try_from(number(item, "from")?).map_err(|e| e.to_string())?;
            let to = usize::try_from(number(item, "to")?).map_err(|e| e.to_string())?;
            let num = usize::try_from(number(item, "number")?).map_err(|e| e.to_string())?;
            let edited = item["edited"].as_bool().unwrap_or(false);
            Ok(writfold_harness::event::PasteBlock {
                from,
                to,
                number: num,
                edited,
            })
        })
        .collect()
}
