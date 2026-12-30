//! A scripted model read from a file (#483): no provider, the same engine,
//! Core's real policy and tools. The file is JSON:
//!
//! ```json
//! {"prompt": "Review the config default.",
//!  "turns": [[{"text": "Reading it."}, {"call": {"tool": "read", "kind": "read",
//!              "subject": "src/config.rs", "args": "L1-L9"}}],
//!            ["done"]]}
//! ```
//!
//! Each entry of `turns` is one model response, in order; a response the
//! script does not have ends the turn. A turn written `"hold"` is the last: the
//! request it stands for is never answered. `children` scripts spawned agents by
//! their number. A step `{"usage": {"input": 9, "cached": 0, "output": 1}}`
//! says what the response cost.
use serde_json::Value;
use writfold_harness::{
    event::Used, id::AgentId, mock::ScriptedModel, port::ModelStep, tool::Kind,
};

/// The parsed script: the prompt and the model it drives.
pub struct Script {
    pub prompt: String,
    pub model: ScriptedModel,
}

pub(crate) fn kind(name: &str) -> Result<Kind, String> {
    Ok(match name {
        "read" => Kind::Read,
        "write" => Kind::Write,
        "shell" => Kind::Shell,
        "kb" => Kind::Kb,
        "skill" => Kind::Skill,
        "spawn" => Kind::Spawn,
        "mail" => Kind::Mail,
        "deliver" => Kind::Deliver,
        "publish" => Kind::Publish,
        "commit" => Kind::Commit,
        "worktree" => Kind::Worktree,
        "push" => Kind::Push,
        "forward" => Kind::Forward,
        "web" => Kind::Web,
        "ask" => Kind::Ask,
        "report" => Kind::Report,
        other => return Err(format!("unknown call kind {other:?}")),
    })
}

fn step(value: &Value) -> Result<ModelStep, String> {
    if value == "done" {
        return Ok(ModelStep::Done);
    }
    if let Some(text) = value["text"].as_str() {
        return Ok(ModelStep::Text(text.to_owned()));
    }
    // What the response cost, as a provider would report it (#1419).
    if let used @ Value::Object(_) = &value["usage"] {
        let part = |name: &str| used[name].as_u64();
        return Ok(ModelStep::Usage(Used {
            total: part("input").and_then(|i| i.checked_add(part("output")?)),
            input: part("input"),
            cached: part("cached"),
            written: None,
            after: part("after"),
            output: part("output"),
        }));
    }
    let call = &value["call"];
    let field = |name: &str| call[name].as_str().unwrap_or("").to_owned();
    if call.is_object() {
        return Ok(ModelStep::Call {
            tool: field("tool"),
            kind: kind(call["kind"].as_str().unwrap_or(""))?,
            subject: field("subject"),
            args: field("args"),
        });
    }
    Err(format!("not a step: {value}"))
}

/// Read a script's text.
pub fn parse(text: &str) -> Result<Script, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("script: {e}"))?;
    let prompt = value["prompt"]
        .as_str()
        .ok_or("script: no \"prompt\"")?
        .to_owned();
    let mut batches = Vec::new();
    let mut hold = false;
    for turn in value["turns"].as_array().ok_or("script: no \"turns\"")? {
        if turn == "hold" {
            hold = true;
            break;
        }
        let steps = turn.as_array().ok_or("script: a turn is a list of steps")?;
        batches.push(steps.iter().map(step).collect::<Result<Vec<_>, _>>()?);
    }
    let mut model = ScriptedModel::default();
    model.script(AgentId::MAIN, batches);
    if hold {
        model.hold(AgentId::MAIN);
    }
    // `children` scripts the agents the engine numbers from 1, in the order
    // they are spawned: `{"1": [turns…], "2": [turns…]}` (#526).
    if let Some(children) = value["children"].as_object() {
        for (number, turns) in children {
            let id: u32 = number
                .parse()
                .map_err(|why| format!("script: child {number:?} is not an agent number: {why}"))?;
            let turns = turns
                .as_array()
                .ok_or("script: a child's turns are a list")?;
            let mut batches = Vec::new();
            for turn in turns {
                let steps = turn.as_array().ok_or("script: a turn is a list of steps")?;
                batches.push(steps.iter().map(step).collect::<Result<Vec<_>, _>>()?);
            }
            model.script(AgentId(id), batches);
        }
    }
    Ok(Script { prompt, model })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_reads_prompt_text_calls_and_done() -> Result<(), String> {
        let script = parse(
            r#"{"prompt": "go", "turns": [[{"text": "hi"},
            {"call": {"tool": "kb", "kind": "kb", "subject": "find x"}}], ["done"]]}"#,
        )?;
        assert_eq!(script.prompt, "go");
        assert!(parse(r#"{"prompt": "go", "turns": [[{"call": {"kind": "teleport"}}]]}"#).is_err());
        Ok(())
    }
}
