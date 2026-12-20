//! A stop rule that blocks (#184): `action = "block"` with `limit = N`
//! ends a turn with `decision: "block"` while its requirement is unmet, at
//! most N times a turn; a session with no run is unmet under
//! `run.current`; `guard check --event stop` is the same decision.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::rules;
use writfold_kb::hook::{HookEnv, HookOutput, run};

const BLOCK: &str = "schema = \"writfold-guard-rule/1\"\nid = \"finish\"\nevent = \"stop\"\nrequire = [\"run.current\"]\naction = \"block\"\nlimit = 2\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW + 3600),
    }
}

fn stop(w: &World, active: bool) -> HookOutput {
    let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "Stop", "stop_hook_active": active,
        "last_assistant_message": "Done."});
    run("stop", &input.to_string(), &env(w))
}

fn blocked(out: &HookOutput) -> TestResult<Option<String>> {
    if out.stdout.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    if value["decision"] != "block" {
        return Ok(None);
    }
    Ok(value["reason"].as_str().map(str::to_owned))
}

fn draft(w: &World) -> TestResult<Value> {
    let text = std::fs::read_to_string(w.kb.join(".git/writfold/drafts/s1.json"))?;
    Ok(serde_json::from_str(&text)?)
}

#[test]
fn a_blocking_rule_blocks_at_most_its_limit_a_turn() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/finish.toml"), BLOCK)?;
    let first = blocked(&stop(&w, false))?.ok_or("the first stop of a turn with no run blocks")?;
    assert!(
        first.contains("writfold guard rule finish") && first.contains("no current KB run"),
        "{first}"
    );
    assert!(first.contains("block 1 of 2 this turn"), "{first}");
    let second = blocked(&stop(&w, true))?.ok_or("the second stop blocks")?;
    assert!(second.contains("block 2 of 2"), "{second}");
    assert_eq!(blocked(&stop(&w, true))?, None, "the limit is spent");
    let spent = draft(&w)?;
    let line = spent["stop_block_spent"].as_str().ok_or("spent recorded")?;
    assert!(
        line.contains("finish (.writfold/guards/finish.toml)"),
        "{line}"
    );
    assert!(
        blocked(&stop(&w, false))?.is_some(),
        "a new turn starts at zero"
    );
    Ok(())
}

#[test]
fn check_event_stop_is_the_same_decision() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/finish.toml"), BLOCK)?;
    let args = Args {
        stop: true,
        session: Some("s1".into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let out = check(&args, &env(&w));
    assert_eq!(out.exit, 3, "{} {}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .starts_with("stop [block] writfold guard rule finish"),
        "{}",
        out.stdout
    );
    let bare = Args {
        stop: true,
        ..Args::default()
    };
    assert_eq!(check(&bare, &env(&w)).exit, 1);
    Ok(())
}

#[test]
fn a_stop_rule_takes_only_block_and_a_limit_in_range() -> TestResult {
    let path = ".writfold/guards/finish.toml";
    let base = "schema = \"writfold-guard-rule/1\"\nid = \"finish\"\nevent = \"stop\"\nrequire = [\"run.current\"]\n";
    let ok = rules::parse(&format!("{base}action = \"block\"\n"), "finish", path)
        .map_err(|r| writfold_kb::defs::why(&r))?;
    assert_eq!(ok.block, Some(1));
    assert_eq!(
        rules::parse(base, "finish", path)
            .map_err(|r| writfold_kb::defs::why(&r))?
            .block,
        None
    );
    for (extra, want) in [
        ("action = \"deny\"\n", "a stop rule's action is \"block\""),
        ("action = \"block\"\nlimit = 9\n", "limit"),
        ("limit = 2\n", "`limit` needs action = \"block\""),
    ] {
        let Err(report) = rules::parse(&format!("{base}{extra}"), "finish", path) else {
            return Err(format!("accepted: {extra}").into());
        };
        let said: String = report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect();
        assert!(said.contains(want), "{extra}: {said}");
    }
    Ok(())
}

/// #719: a stop rule logs one `matched` entry per rule, rule file digest
/// and session, with no text of the turn; `guard log` has a row for it
/// with the sessions that met it, and a stop rule never judged is
/// `!unmatched`.
#[test]
fn a_stop_rules_first_match_in_a_session_is_logged_once() -> TestResult {
    use writfold_kb::Verb;
    use writfold_kb::guard::GuardVerb;
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/finish.toml"), BLOCK)?;
    let log = || -> TestResult<Vec<Value>> {
        let text =
            std::fs::read_to_string(w.kb.join(".git/writfold/guard-log.jsonl")).unwrap_or_default();
        Ok(text
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<_, _>>()?)
    };
    let rows = |w: &World| -> TestResult<(String, u8)> {
        let mut request = w.request(Verb::Guard(GuardVerb::Log {
            rule: None,
            since: None,
        }));
        request.cwd = w.code.clone();
        let out = writfold_kb::run(&request)?;
        Ok((out.text, out.exit))
    };
    let (before, exit) = rows(&w)?;
    assert!(before.contains("!unmatched"), "{before}");
    assert_eq!(exit, 2);
    assert!(blocked(&stop(&w, false))?.is_some());
    assert!(blocked(&stop(&w, true))?.is_some());
    let matched: Vec<Value> = log()?
        .into_iter()
        .filter(|e| e["kind"] == "matched")
        .collect();
    assert_eq!(
        matched.len(),
        1,
        "one per rule, digest and session: {matched:?}"
    );
    let e = &matched[0];
    assert_eq!(
        (
            e["rule"].as_str(),
            e["session"].as_str(),
            e["decided"].as_str()
        ),
        (Some("finish"), Some("s1"), Some("block"))
    );
    assert!(e.get("command").is_none() && e.get("owes").is_none(), "{e}");
    let (after, _) = rows(&w)?;
    assert!(
        after.contains("guard-log finish") && after.contains("sessions=1/1"),
        "{after}"
    );
    assert!(!after.contains("!unmatched"), "{after}");
    Ok(())
}
