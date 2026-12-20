//! Audit mode on stop rules (#508): a stop rule in audit is judged as an
//! enforcing one, logged, and never decides the turn. Spends nothing of an
//! enforcing rule's limit or of the once-per-session nudge, changes no
//! other rule, and the same rule file reads the same under `guard check`.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::guard::GuardVerb;
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::rules;
use writfold_kb::hook::{HookEnv, HookOutput, run};

const BLOCK: &str = "schema = \"writfold-guard-rule/1\"\nid = \"finish\"\nevent = \"stop\"\nrequire = [\"run.current\"]\naction = \"block\"\nlimit = 1\n";
const NUDGE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"nudge\"\nevent = \"stop\"\nrequire = [\"run.current\"]\n";
const AUDIT: &str = "mode = \"audit\"\naudit_until = \"2099-12-31\"\n";

fn put(w: &World, id: &str, text: &str, audit: bool) -> TestResult {
    let path = w.kb.join(format!(".writfold/guards/{id}.toml"));
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    let text = text.replace("id = \"finish\"", &format!("id = \"{id}\""));
    let text = text.replace("id = \"nudge\"", &format!("id = \"{id}\""));
    std::fs::write(path, format!("{text}{}", if audit { AUDIT } else { "" }))?;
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
        "hook_event_name": "Stop", "stop_hook_active": active, "last_assistant_message": "Done."});
    run("stop", &input.to_string(), &env(w))
}

fn log(w: &World) -> TestResult<Vec<Value>> {
    let text = std::fs::read_to_string(w.kb.join(".git/writfold/guard-log.jsonl"))?;
    let all: Vec<Value> = text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    // The evaluations; a rule's first match in a session (#719) is its own
    // kind of entry, tested in guard_stop_block.
    Ok(all.into_iter().filter(|e| e["kind"] != "matched").collect())
}

fn draft(w: &World) -> TestResult<Value> {
    let text = std::fs::read_to_string(w.kb.join(".git/writfold/drafts/s1.json"))?;
    Ok(serde_json::from_str(&text)?)
}

#[test]
fn an_audit_blocking_rule_ends_the_turn_and_is_logged() -> TestResult {
    let w = world(&[])?;
    put(&w, "finish", BLOCK, true)?;
    let out = stop(&w, false);
    assert_eq!(
        out.stdout, "",
        "an audit rule prints nothing to the harness"
    );
    assert!(
        out.stderr
            .contains("guard rule finish (audit) would block: "),
        "{}",
        out.stderr
    );
    let entries = log(&w)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (
            entries[0]["event"].as_str(),
            entries[0]["decided"].as_str(),
            entries[0]["effect"].as_str(),
            entries[0]["mode"].as_str()
        ),
        (Some("stop"), Some("block"), Some("pass"), Some("audit"))
    );
    assert_eq!(
        draft(&w)?["stop_blocked"],
        0,
        "an audit rule spends no block"
    );
    // A pass is logged too: with a current run the rule is met.
    Ok(())
}

#[test]
fn an_audit_rule_beside_an_enforcing_one_changes_nothing_of_it() -> TestResult {
    let w = world(&[])?;
    put(&w, "finish", BLOCK, false)?;
    put(&w, "soak", BLOCK, true)?;
    let first = stop(&w, false);
    let value: Value = serde_json::from_str(&first.stdout)?;
    let reason = value["reason"]
        .as_str()
        .ok_or("the enforcing rule blocks")?;
    assert!(
        reason.contains("rule finish ") && !reason.contains("rule soak "),
        "{reason}"
    );
    assert!(reason.contains("block 1 of 1"), "{reason}");
    // The limit was spent by the enforcing rule alone: the next stop ends.
    assert_eq!(stop(&w, true).stdout, "");
    assert_eq!(log(&w)?.iter().filter(|e| e["rule"] == "soak").count(), 2);
    Ok(())
}

#[test]
fn an_audit_nudge_does_not_set_the_flag_or_continue_the_turn() -> TestResult {
    let w = world(&[])?;
    put(&w, "nudge", NUDGE, true)?;
    let out = stop(&w, false);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.contains("(audit) would nudge: "),
        "{}",
        out.stderr
    );
    assert!(draft(&w)?.get("nudged").is_none(), "the flag stays unset");
    assert_eq!(log(&w)?[0]["decided"], "nudge");
    // An enforcing nudge added later still fires: nothing was used up.
    put(&w, "real", NUDGE, false)?;
    let out = stop(&w, false);
    assert!(out.stdout.contains("rule real "), "{}", out.stdout);
    Ok(())
}

#[test]
fn mode_is_still_closed_to_other_words_on_a_stop_rule() {
    let rule = |mode: &str| match mode {
        "audit" => format!("{BLOCK}mode = \"audit\"\naudit_until = \"2099-12-31\"\n"),
        _ => format!("{BLOCK}mode = \"{mode}\"\n"),
    };
    assert!(rules::parse(&rule("audit"), "finish", "f.toml").is_ok());
    assert!(rules::parse(&rule("enforce"), "finish", "f.toml").is_ok());
    assert!(rules::parse(&rule("warn"), "finish", "f.toml").is_err());
}

#[test]
fn guard_check_exits_zero_and_says_so_where_only_audit_rules_are_unmet() -> TestResult {
    let w = world(&[])?;
    put(&w, "finish", BLOCK, true)?;
    let args = Args {
        stop: true,
        session: Some("s1".into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let out = check(&args, &env(&w));
    assert_eq!(out.exit, 0, "{}", out.stdout);
    assert!(out.stderr.contains("(audit) would block"), "{}", out.stderr);
    assert!(out.stdout.contains("decision=allow"), "{}", out.stdout);
    Ok(())
}

fn guard(w: &World, verb: GuardVerb) -> TestResult<(Value, u8)> {
    let mut request = w.request(Verb::Guard(verb));
    request.cwd = w.code.clone();
    request.now = Some(NOW + 3600);
    request.json = true;
    let output = writfold_kb::run(&request)?;
    Ok((serde_json::from_str(&output.text)?, output.exit))
}

#[test]
fn status_and_log_show_the_audit_stop_rule() -> TestResult {
    let w = world(&[])?;
    put(&w, "finish", BLOCK, true)?;
    let (status, exit) = guard(&w, GuardVerb::Status)?;
    assert_eq!(exit, 2, "{status}");
    let row = status["rows"]
        .as_array()
        .and_then(|r| r.iter().find(|r| r["id"] == "finish"))
        .ok_or("a row")?;
    assert_eq!(row["status"], "would-block", "{row}");
    assert_eq!(row["flags"], json!(["audit until 2099-12-31"]), "{row}");
    stop(&w, false);
    let (report, exit) = guard(
        &w,
        GuardVerb::Log {
            rule: None,
            since: None,
        },
    )?;
    let text = report.to_string();
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("would-deny=1") || text.contains("would-block"),
        "{text}"
    );
    Ok(())
}
