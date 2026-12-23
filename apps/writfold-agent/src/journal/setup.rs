//! The host's configuration as a journal line (#456).
use serde_json::{Value, json};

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
    json!({
        "change": standing_word(s.change), "network": standing_word(s.network),
        "folders": standing_word(s.folders), "deliver": standing_word(s.deliver),
        "publish": standing_word(s.publish), "outside": standing_word(s.outside),
        "web": standing_word(s.web), "report": standing_word(s.report),
        "web_operator": s.web_operator,
        "web_project": s.web_project,
        "servers": s.servers.iter().map(|x| json!([x.name, x.command])).collect::<Vec<_>>(),
        "never_outside": s.never_outside,
        "confirm": s.confirm, "ask_wait_s": s.ask_wait_s,
        "tasks": [s.tasks.session, s.tasks.agent, s.tasks.hours, s.tasks.wakes, s.tasks.wake],
        "own_trees": setup.own_trees, "no_operator": setup.no_operator,
    })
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

/// `[tasks]` as journaled; a journal from before it had none of it said.
fn tasks_of(v: &Value) -> Result<writfold_harness::standings::Tasks, String> {
    if v.is_null() {
        return Ok(Default::default());
    }
    let number = |at: usize| {
        v[at]
            .as_u64()
            .ok_or("configure: a task setting is not a number")
    };
    let small =
        |at| usize::try_from(number(at)?).map_err(|_| "configure: a task setting is too big");
    Ok(writfold_harness::standings::Tasks {
        session: small(0)?,
        agent: small(1)?,
        hours: number(2)?,
        wakes: u32::try_from(number(3)?).map_err(|_| "configure: too many wakes")?,
        wake: v[4]
            .as_bool()
            .ok_or("configure: wake is not true or false")?,
    })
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
            change: standing_of(v, "change")?,
            network: standing_of(v, "network")?,
            folders: standing_of(v, "folders")?,
            deliver: standing_of(v, "deliver")?,
            publish: standing_of(v, "publish")?,
            outside: standing_of(v, "outside")?,
            web: standing_of(v, "web")?,
            report: standing_of(v, "report")?,
            web_operator: words_of(&v["web_operator"])?,
            web_project: match &v["web_project"] {
                Value::Null => None,
                list => Some(words_of(list)?),
            },
            servers,
            never_outside,
            confirm: v["confirm"].as_bool().ok_or("configure: no confirm")?,
            ask_wait_s: v["ask_wait_s"].as_u64(),
            tasks: tasks_of(&v["tasks"])?,
        },
        own_trees: v["own_trees"].as_bool().ok_or("configure: no own_trees")?,
        no_operator: v["no_operator"]
            .as_bool()
            .ok_or("configure: no no_operator")?,
    })
}
