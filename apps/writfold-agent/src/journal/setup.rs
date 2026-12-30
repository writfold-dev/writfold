//! The host's configuration as a journal line (#456).
use serde_json::{Value, json};
use writfold_harness::standings::{DECLARED, ModeSet, Words};

fn standing_word(standing: writfold_core::native::approval::Standing) -> &'static str {
    use writfold_core::native::approval::Standing;
    match standing {
        Standing::Held => "held",
        Standing::Ask => "ask",
        Standing::Off => "off",
    }
}

/// The host's configuration, as a session journals it.
pub(super) fn encode(setup: &writfold_harness::event::Setup) -> Value {
    let s = &setup.standings;
    let mut line = json!({
        "operator": words(&s.operator),
        "project": words(&s.project),
        "report": standing_word(s.report),
        "web_operator": s.web_operator,
        "web_project": s.web_project,
        "servers": s.servers.iter().map(|x| json!([x.name, x.command])).collect::<Vec<_>>(),
        "never_outside": s.never_outside,
        "confirm": false, "ask_wait_s": s.ask_wait_s,
        "modes": modes(&s.modes),
        "own_trees": setup.own_trees, "no_operator": setup.no_operator,
    });
    if !setup.former_addresses {
        line["plain_addresses"] = Value::Bool(true);
    }
    // Only where a file sets it: a journal without it reads as before.
    if let Some(requests) = setup.requests {
        line["requests"] = Value::from(requests);
    }
    if let Some((limit, hard)) = setup.compact {
        line["compact"] = json!([limit, hard]);
    }
    line
}

/// One file's words, by their names; a reach it does not name is absent.
fn words(said: &Words) -> Value {
    let named = DECLARED.into_iter().filter_map(|reach| {
        let word = standing_word(said.get(reach)?);
        Some((reach.name().to_owned(), Value::from(word)))
    });
    Value::Object(named.collect())
}

fn words_said(v: &Value, file: &str) -> Result<Words, String> {
    if !v[file].is_object() {
        return Err(format!("configure: no {file} words"));
    }
    let mut said = Words::default();
    for reach in DECLARED {
        if v[file].get(reach.name()).is_some() {
            let standing = standing_of(&v[file], reach.name())?;
            if let Some(slot) = said.slot(reach) {
                *slot = Some(standing);
            }
        }
    }
    Ok(said)
}

fn modes(set: &ModeSet) -> Value {
    json!({
        "flag": set.flag.map(super::codec::mode_name),
        "file": set.file.map(super::codec::mode_name),
        "ceiling": super::codec::mode_name(set.ceiling),
        "kept": set.kept,
        "resumed": set.resumed,
    })
}

/// A journal from before the four modes says nothing of them: its sitting
/// goes on in the mode the journal reached.
fn modes_of(v: &Value) -> ModeSet {
    let mode = |key: &str| v[key].as_str().and_then(super::codec::mode_of);
    ModeSet {
        flag: mode("flag"),
        file: mode("file"),
        ceiling: mode("ceiling").unwrap_or(writfold_harness::event::Mode::Open),
        kept: v["kept"].as_bool().unwrap_or(false),
        resumed: v["resumed"].as_bool().unwrap_or(true),
    }
}

fn standing_of(v: &Value, key: &str) -> Result<writfold_core::native::approval::Standing, String> {
    use writfold_core::native::approval::Standing;
    match v[key].as_str() {
        Some("held") => Ok(Standing::Held),
        Some("ask") => Ok(Standing::Ask),
        Some("off") => Ok(Standing::Off),
        _ => Err(format!("configure: {key} is not a standing")),
    }
}

fn words_of(v: &Value) -> Result<Vec<String>, String> {
    v.as_array()
        .ok_or("configure: not a list")?
        .iter()
        .map(|w| {
            w.as_str()
                .map(str::to_owned)
                .ok_or("configure: not text".to_owned())
        })
        .collect()
}

/// The rows of the whole lines `ended` that configure a sitting and name no
/// number of requests.
pub(super) fn unnumbered(ended: &[u8]) -> std::collections::BTreeSet<usize> {
    let none = |raw: &[u8]| {
        let line = serde_json::from_slice::<Value>(raw).unwrap_or(Value::Null);
        let configure = &line["applied"]["configure"];
        configure.is_object() && configure["requests"].is_null()
    };
    (ended.split_inclusive(|byte| *byte == b'\n'))
        .enumerate()
        .filter_map(|(at, raw)| none(raw).then_some(at))
        .collect()
}

pub(super) fn decode(v: &Value) -> Result<writfold_harness::event::Setup, String> {
    use writfold_harness::standings::{Server, Standings};
    let servers = v["servers"]
        .as_array()
        .ok_or("configure: no servers")?
        .iter()
        .map(|row| {
            Ok(Server {
                name: row[0]
                    .as_str()
                    .ok_or("configure: a server without a name")?
                    .to_owned(),
                command: words_of(&row[1])?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let never_outside = v["never_outside"]
        .as_array()
        .ok_or("configure: no never_outside")?
        .iter()
        .map(words_of)
        .collect::<Result<Vec<_>, String>>()?;
    Ok(writfold_harness::event::Setup {
        standings: Standings {
            operator: words_said(v, "operator")?,
            project: words_said(v, "project")?,
            report: standing_of(v, "report")?,
            web_operator: words_of(&v["web_operator"])?,
            web_project: match &v["web_project"] {
                Value::Null => None,
                list => Some(words_of(list)?),
            },
            servers,
            never_outside,
            modes: modes_of(&v["modes"]),
            ask_wait_s: v["ask_wait_s"].as_u64(),
            rules: Default::default(),
        },
        // A journal that names no number is from when it was 100 (#1581).
        requests: v["requests"].as_u64().or(Some(100)),
        compact: v["compact"]
            .as_array()
            .filter(|pair| pair.len() == 2)
            .and_then(|pair| Some((pair[0].as_u64()?, pair[1].as_u64()?))),
        own_trees: v["own_trees"].as_bool().ok_or("configure: no own_trees")?,
        former_addresses: match v.get("plain_addresses") {
            None => true,
            Some(Value::Bool(true)) => false,
            Some(_) => return Err("configure: invalid plain_addresses".into()),
        },
        no_operator: v["no_operator"]
            .as_bool()
            .ok_or("configure: no no_operator")?,
    })
}
