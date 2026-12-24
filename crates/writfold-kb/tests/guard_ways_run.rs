//! The ways past a guard, run (#249): every row of `TABLE` that is not a
//! file edit, run as its command is printed in a fixture KB, leaves a file
//! under its `record` pattern (read from the KB, so a wrong pattern fails),
//! and no way that sets an obligation aside makes the gate read
//! `satisfied`. Each `meet` row (agent) run as printed makes the
//! requirement it is for read met. Rows with `kind = "edit"` are out of
//! scope: they are edits of `.writfold/` files, not commands. The gate
//! and plan rows are here; the delivery, close and `guard record` rows
//! are in `guard_ways_run_more.rs`.
mod checklist;
mod repin;
mod support;
mod ways_run;

use checklist::{RUN, UNIT, gate, put, standing, status};
use repin::{STRICTER, attest, plan, set_up};
use support::{NOW, TestResult, World, world};
use ways_run::{leaves, snapshot};
use writfold_kb::Verb;
use writfold_kb::gate::set_aside_verb::SetAsideArgs;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::hook::HookEnv;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};

const FAILS: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"false\"]\ntimeout_seconds = 30\nscope = [\"src/ledger.rs\"]\n";
const REVIEW: &str = "schema = \"writfold-gate/1\"\nid = \"review\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\n";
const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"REQUIRE\"]\naction = \"deny\"\n";

fn say(w: &World, kind: Kind, id: &str, text: &str) -> TestResult {
    let verb = GateVerb::Say(Say {
        about: Vec::new(),
        kind,
        id: id.into(),
        text: text.into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    writfold_kb::run(&w.request(Verb::Gate(verb)))?;
    Ok(())
}

fn run_gate(w: &World, id: &str) -> TestResult<(String, u8)> {
    let verb = GateVerb::Run {
        about: Vec::new(),
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    };
    gate(w, verb)
}

/// The guard's exit for `git commit` under a rule requiring `require`.
fn exit_for(w: &World, require: &str) -> TestResult<u8> {
    put(
        &w.kb.join(".writfold/guards/commit.toml"),
        &COMMIT.replace("REQUIRE", require),
    )?;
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
    Ok(check(&args, &env).exit)
}

fn current(w: &World) -> TestResult {
    put(&w.kb.join(".git/writfold/current-run"), &format!("{RUN}\n"))
}

#[test]
fn waive_and_attest_leave_statements_and_never_read_satisfied() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FAILS)?;
    put(&w.kb.join(".writfold/gates/review.toml"), REVIEW)?;
    run_gate(&w, "unit")?;
    let before = snapshot(&w)?;
    say(&w, Kind::Waived, "unit", "fails on this host only")?;
    let waived = snapshot(&w)?;
    leaves(
        "writfold kb gate waive <id> --reason TEXT --by WHO",
        &before,
        &waived,
    )?;
    say(&w, Kind::Attested, "review", "read the diff")?;
    leaves(
        "writfold kb gate attest <id> --statement TEXT --by WHO",
        &waived,
        &snapshot(&w)?,
    )?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text, "unit"), "waived", "{text}");
    assert_eq!(standing(&text, "review"), "attested", "{text}");
    assert!(!text.contains("[satisfied]"), "{text}");
    Ok(())
}

#[test]
fn set_aside_leaves_a_statement_and_the_gate_is_not_satisfied() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    let old = format!("runs/{RUN}/gates/unit-20261101T000000Z-aaaaaa.json");
    put(&w.kb.join(&old), "{\"schema\": \"writfold-receipt/1\"}\n")?;
    let before = snapshot(&w)?;
    let verb = GateVerb::SetAside(SetAsideArgs {
        files: vec![old],
        reason: "written before v0.6.0-dev.19".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
    });
    let (text, exit) = gate(&w, verb)?;
    assert_eq!(exit, 0, "{text}");
    leaves(
        "writfold kb gate set-aside FILE... --reason TEXT --by WHO",
        &before,
        &snapshot(&w)?,
    )?;
    // The set-aside file no longer holds the gates, but nothing was run:
    // the gate does not read satisfied.
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text, "unit"), "open", "{text}");
    assert!(text.contains("!set-aside") && !text.contains("[satisfied]"));
    Ok(())
}

#[test]
fn plan_skip_and_repin_leave_their_records() -> TestResult {
    let w = set_up(repin::START)?;
    plan(&w, "set")?;
    let before = snapshot(&w)?;
    let (text, exit) = plan(&w, "skip")?;
    assert_eq!(exit, 0, "{text}");
    let after = snapshot(&w)?;
    leaves(
        "writfold kb plan skip --reason TEXT --by WHO",
        &before,
        &after,
    )?;
    let (text, _) = plan(&w, "status")?;
    assert!(!text.contains("[satisfied]"), "{text}");
    put(&w.kb.join(".writfold/gates/note.md"), STRICTER)?;
    let (text, exit) = plan(&w, "repin")?;
    assert_eq!(exit, 0, "{text}");
    leaves(
        "writfold kb plan repin --reason TEXT --by WHO",
        &after,
        &snapshot(&w)?,
    )?;
    Ok(())
}

#[test]
fn gate_run_meets_gates_met() -> TestResult {
    let w = world(&[])?;
    current(&w)?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    assert_eq!(exit_for(&w, "gates.met")?, 3, "owed before");
    let before = snapshot(&w)?;
    let (text, exit) = run_gate(&w, "unit")?;
    assert_eq!(exit, 0, "{text}");
    leaves("writfold kb gate run <id>", &before, &snapshot(&w)?)?;
    assert_eq!(exit_for(&w, "gates.met")?, 0, "met after");
    Ok(())
}

#[test]
fn checkpoint_new_run_meets_run_current() -> TestResult {
    let w = world(&[])?;
    assert_eq!(exit_for(&w, "run.current")?, 3, "no current run before");
    let before = snapshot(&w)?;
    let verb = Verb::Write(Write::Checkpoint(Checkpoint {
        artifacts: Vec::new(),
        run: None,
        new_run: Some(NewRun {
            project: "harbor".into(),
            task: "Meet the rule".into(),
            mode: None,
            key: None,
        }),
        note: "start".into(),
    }));
    let (text, exit) = w.run(&w.request(verb))?;
    assert_eq!(exit, 0, "{text}");
    leaves(
        "writfold kb checkpoint --new-run --project P --task T --note TEXT",
        &before,
        &snapshot(&w)?,
    )?;
    assert_eq!(exit_for(&w, "run.current")?, 0, "a current run after");
    Ok(())
}

#[test]
fn plan_advance_moves_the_plan() -> TestResult {
    let w = set_up(repin::START)?;
    plan(&w, "set")?;
    let (first, _) = plan(&w, "status")?;
    attest(&w)?;
    let before = snapshot(&w)?;
    let (text, exit) = plan(&w, "advance")?;
    assert_eq!(exit, 0, "{text}");
    leaves("writfold kb plan advance", &before, &snapshot(&w)?)?;
    let (after, _) = plan(&w, "status")?;
    assert_ne!(first, after, "the plan moved to its next step");
    Ok(())
}
