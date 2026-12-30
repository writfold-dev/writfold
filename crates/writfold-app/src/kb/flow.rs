//! `writfold kb flow <subcommand>` (#721, #1883, #1884, #1885, #1889):
//! `show`, `status`, `enter`, `leave`, `similar`, `account`, `seal`, `check`.
use super::Outcome;
use std::path::PathBuf;
use writfold_kb::guard::flow_verb::{Action, Actor, Args, run};

pub const HELP: &str = "usage: writfold kb flow <subcommand> [OPTIONS]
  show [ID] [--check FILE]     print generated flow text (or check FILE)
  status [--session ID]        show active flow pipeline or `flow: none`
  enter ID [--actor WHO]       enter a declared flow (operator or model)
  leave [--actor WHO]          leave the active flow (operator only)
  similar STATEMENT            verify and record similar places
  account [--session ID]       print ~10-line end-of-run account
  seal GATE --run RUN [...]    seal check files before work begins
  check                        check guideline `applies_to` coverage
";

fn parse_actor(word: &str) -> Result<Actor, String> {
    match word {
        "operator" => Ok(Actor::Operator),
        "model" => Ok(Actor::Model),
        "host" => Ok(Actor::Host),
        other => Err(format!(
            "unknown actor {other:?} (expected operator, model, host)"
        )),
    }
}

fn parse_u32(flag: &str, raw: Option<&String>) -> Result<u32, String> {
    let text = raw.ok_or_else(|| format!("{flag} needs a number"))?;
    text.parse::<u32>()
        .map_err(|_| format!("{flag} expects a non-negative integer, got {text:?}"))
}

fn parse_common(
    word: &str,
    rest: &mut std::slice::Iter<'_, String>,
    args: &mut Args,
) -> Result<bool, String> {
    match word {
        "--kb" => {
            let v = rest.next().ok_or("--kb needs a value")?;
            args.kb = Some(PathBuf::from(v));
            Ok(true)
        }
        "--cwd" => {
            let v = rest.next().ok_or("--cwd needs a value")?;
            args.cwd = PathBuf::from(v);
            Ok(true)
        }
        "--session" => {
            let v = rest.next().ok_or("--session needs a value")?;
            args.session = Some(v.clone());
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn parse_show(rest: &mut std::slice::Iter<'_, String>, args: &mut Args) -> Result<(), String> {
    args.action = Action::Show;
    while let Some(word) = rest.next() {
        if parse_common(word, rest, args)? {
            continue;
        }
        match word.as_str() {
            "--check" => {
                let v = rest.next().ok_or("--check needs a value")?;
                args.check = Some(PathBuf::from(v));
            }
            id if !id.starts_with('-') && args.id.is_none() => args.id = Some(id.to_owned()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(())
}

fn parse_seal(rest: &mut std::slice::Iter<'_, String>, args: &mut Args) -> Result<(), String> {
    let mut gate: Option<String> = None;
    let mut run_id = "default".to_owned();
    let mut held_out = false;
    let mut checks = Vec::new();
    let (mut caught, mut planted) = (0u32, 0u32);
    while let Some(word) = rest.next() {
        if parse_common(word, rest, args)? {
            continue;
        }
        match word.as_str() {
            "--run" => run_id = rest.next().ok_or("--run needs a value")?.clone(),
            "--held-out" => held_out = true,
            "--check" => checks.push(rest.next().ok_or("--check needs a path")?.clone()),
            "--caught" => caught = parse_u32("--caught", rest.next())?,
            "--planted" => planted = parse_u32("--planted", rest.next())?,
            g if !g.starts_with('-') && gate.is_none() => gate = Some(g.to_owned()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let gate = gate.ok_or("seal requires a gate ID")?;
    args.action = Action::Seal {
        gate,
        run: run_id,
        held_out,
        checks,
        caught,
        planted,
    };
    Ok(())
}

fn parse_only(
    rest: &mut std::slice::Iter<'_, String>,
    args: &mut Args,
    action: Action,
) -> Result<(), String> {
    args.action = action;
    while let Some(w) = rest.next() {
        if !parse_common(w, rest, args)? {
            return Err(format!("unknown argument {w:?}"));
        }
    }
    Ok(())
}

fn parse_enter(rest: &mut std::slice::Iter<'_, String>, args: &mut Args) -> Result<(), String> {
    let (mut flow_id, mut actor) = (None, Actor::Operator);
    while let Some(w) = rest.next() {
        if parse_common(w, rest, args)? {
            continue;
        }
        match w.as_str() {
            "--actor" => actor = parse_actor(rest.next().ok_or("--actor needs a value")?)?,
            id if !id.starts_with('-') && flow_id.is_none() => flow_id = Some(id.to_owned()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    args.action = Action::Enter {
        flow_id: flow_id.ok_or("enter requires a flow ID")?,
        actor,
    };
    Ok(())
}

fn parse_leave(rest: &mut std::slice::Iter<'_, String>, args: &mut Args) -> Result<(), String> {
    let mut actor = Actor::Operator;
    while let Some(w) = rest.next() {
        if parse_common(w, rest, args)? {
            continue;
        }
        match w.as_str() {
            "--actor" => actor = parse_actor(rest.next().ok_or("--actor needs a value")?)?,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    args.action = Action::Leave { actor };
    Ok(())
}

fn parse_similar(rest: &mut std::slice::Iter<'_, String>, args: &mut Args) -> Result<(), String> {
    let mut parts = Vec::new();
    while let Some(w) = rest.next() {
        if !parse_common(w, rest, args)? {
            parts.push(w.as_str());
        }
    }
    if parts.is_empty() {
        return Err("similar requires a statement".into());
    }
    args.action = Action::Similar {
        statement: parts.join(" "),
    };
    Ok(())
}

fn parse(words: &[String], cwd: PathBuf) -> Result<Args, String> {
    let mut args = Args {
        cwd,
        ..Args::default()
    };
    let mut rest = words.iter();
    let sub = rest
        .next()
        .map(String::as_str)
        .ok_or("expected a subcommand")?;
    match sub {
        "show" => parse_show(&mut rest, &mut args)?,
        "status" => parse_only(&mut rest, &mut args, Action::Status)?,
        "enter" => parse_enter(&mut rest, &mut args)?,
        "leave" => parse_leave(&mut rest, &mut args)?,
        "similar" => parse_similar(&mut rest, &mut args)?,
        "account" => parse_only(&mut rest, &mut args, Action::Account)?,
        "seal" => parse_seal(&mut rest, &mut args)?,
        "check" => parse_only(&mut rest, &mut args, Action::Check)?,
        other => return Err(format!("unknown flow subcommand {other:?}")),
    }
    Ok(args)
}

/// `writfold kb flow <words>` in `cwd`.
pub fn main(words: &[String], cwd: PathBuf) -> Outcome {
    if words.iter().any(|w| w == "--help" || w == "-h") {
        return Outcome {
            stdout: HELP.into(),
            stderr: String::new(),
            code: 0,
        };
    }
    match parse(words, cwd) {
        Ok(args) => {
            let done = run(&args);
            Outcome {
                stdout: done.stdout,
                stderr: done.stderr,
                code: done.exit,
            }
        }
        Err(why) => Outcome {
            stdout: String::new(),
            stderr: format!("writfold kb flow: {why}\n{HELP}"),
            code: 1,
        },
    }
}
