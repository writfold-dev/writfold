//! The ways past a guard as data (#249): `guard check --json` gives each
//! judged rule its `way_past`, `guard status --ways` prints the table, the
//! guide's "Past a guard" table equals the module's, and a refusal's text
//! still names no waive command.
mod support;

use serde_json::Value;
use std::path::Path;
use support::{NOW, TestResult, world};
use writfold_kb::Verb;
use writfold_kb::guard::GuardVerb;
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::ways::{TABLE, guide_rows};
use writfold_kb::hook::HookEnv;

const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\", \"gates.met\"]\naction = \"deny\"\n";
const NEVER: &str = "schema = \"writfold-guard-rule/1\"\nid = \"never\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"never\"]\naction = \"ask\"\n";

fn guide() -> TestResult<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/hooks.md");
    let text = std::fs::read_to_string(path)?;
    let (_, after) = text.split_once("### Past a guard").ok_or("no section")?;
    let rows = after
        .lines()
        .skip_while(|l| !l.starts_with("|---"))
        .skip(1)
        .take_while(|l| l.starts_with('|'))
        .map(str::to_owned)
        .collect();
    Ok(rows)
}

#[test]
fn the_guides_table_equals_the_modules() -> TestResult {
    assert_eq!(guide()?, guide_rows());
    Ok(())
}

#[test]
fn the_fixed_list_is_person_only_and_meets_are_the_agents() {
    for w in &TABLE {
        let meet = w.kind == "meet";
        assert_eq!(w.actor == "agent", meet, "{}: {}", w.kind, w.command);
        assert!(
            w.command.starts_with("writfold kb")
                || w.command.starts_with("edit")
                || w.command.starts_with("set ")
        );
    }
    for kind in [
        "waive",
        "attest",
        "set-aside",
        "skip",
        "repin",
        "adopt",
        "withdraw",
        "close-incomplete",
        "record",
        "edit",
        "new-session",
    ] {
        assert!(TABLE.iter().any(|w| w.kind == kind), "{kind}");
    }
}

fn checked(w: &support::World, command: &str) -> TestResult<(Value, String)> {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let args = Args {
        kind: Some("shell".into()),
        command: Some(command.into()),
        json: true,
        ..Args::default()
    };
    let out = check(&args, &env);
    Ok((serde_json::from_str(&out.stdout)?, out.stderr))
}

#[test]
fn a_judged_rule_carries_its_ways_past() -> TestResult {
    let w = world(&[])?;
    let dir = w.kb.join(".writfold/guards");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("commit.toml"), COMMIT)?;
    std::fs::write(dir.join("never.toml"), NEVER)?;
    let (value, _) = checked(&w, "git commit -m x")?;
    let ways = value["rules"][0]["way_past"].as_array().ok_or("way_past")?;
    let kinds: Vec<&str> = ways.iter().filter_map(|v| v["kind"].as_str()).collect();
    assert!(
        kinds.contains(&"meet") && kinds.contains(&"waive"),
        "{kinds:?}"
    );
    let meet = ways
        .iter()
        .find(|v| v["kind"] == "meet" && v["command"] == "writfold kb gate run <id>");
    assert!(meet.is_some_and(|m| m["actor"] == "agent"));
    for row in ways {
        for key in ["for", "actor", "kind", "command", "record"] {
            assert!(row[key].is_string(), "{key}");
        }
    }
    let (value, _) = checked(&w, "git push")?;
    assert_eq!(value["rules"][0]["way_past"], serde_json::json!([]));
    Ok(())
}

#[test]
fn a_refusal_names_no_way_past_that_is_for_a_person() -> TestResult {
    let w = world(&[])?;
    let dir = w.kb.join(".writfold/guards");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("commit.toml"), COMMIT)?;
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let args = Args {
        kind: Some("shell".into()),
        command: Some("git commit -m x".into()),
        ..Args::default()
    };
    let out = check(&args, &env);
    let text = format!("{}{}", out.stdout, out.stderr);
    assert!(
        !text.contains("waive") && !text.contains("way_past"),
        "{text}"
    );
    Ok(())
}

#[test]
fn status_ways_prints_the_table() -> TestResult {
    let w = world(&[])?;
    let mut request = w.request(Verb::Guard(GuardVerb::Ways));
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0);
    let value: Value = serde_json::from_str(&text)?;
    assert_eq!(value["ways"].as_array().map(Vec::len), Some(TABLE.len()));
    request.json = false;
    let (text, _) = w.run(&request)?;
    assert!(text.contains("person [waive]") && text.contains("agent [meet]"));
    Ok(())
}
