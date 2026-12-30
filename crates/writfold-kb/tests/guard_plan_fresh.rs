//! Guard `plan.fresh` (#377) through the hook, check and status. The
//! fixture walks real plans and checks what a refusal and a passage leave
//! on the record. Partial judgments are injected in `guard/require/fresh.rs`.
#[path = "delivery_round/helpers.rs"]
mod delivery;
#[path = "guard_plan_fresh/evidence.rs"]
mod evidence;
#[path = "guard_status/helpers.rs"]
mod helpers;
mod support;
mod ways_run;

use helpers::{RUN, UNIT, check, current, definition, hook, row, rule, status};
use serde_json::{Value, json};
use support::{TestResult, World, git, ready};
use writfold_kb::Verb;
use writfold_kb::guard::check::{self as guard, Args};
use writfold_kb::hook::HookEnv;
use writfold_kb::plan::{PlanVerb, Selection};

const FRESH: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"plan.fresh\"]\naction = \"deny\"\n";
const RECORD: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";

fn template(w: &World, steps: &[&str]) -> TestResult {
    let steps: Vec<String> = steps.iter().map(|s| format!("  \"{s}\",\n")).collect();
    let text = format!(
        "schema = \"writfold-plan/1\"\nname = \"relies\"\nsteps = [\n{}]\n",
        steps.concat()
    );
    helpers::put(&w.kb.join(".writfold/plans/relies.toml"), &text)
}

fn plan(w: &World, verb: PlanVerb) -> TestResult<u8> {
    Ok(w.run(&w.request(Verb::Plan(verb)))?.1)
}

fn set(w: &World, steps: &[&str]) -> TestResult {
    template(w, steps)?;
    let set = PlanVerb::Set {
        template: Some("relies".into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    assert_eq!(plan(w, set)?, 0);
    Ok(())
}

fn advance(w: &World) -> TestResult {
    let advance = PlanVerb::Advance {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    assert_eq!(plan(w, advance)?, 0);
    Ok(())
}

fn set_and_advance(w: &World, steps: &[&str]) -> TestResult {
    set(w, steps)?;
    advance(w)
}

fn edit(w: &World) -> TestResult {
    let file = w.kb.join(RECORD);
    let text = format!("{}\nA later finding.\n", std::fs::read_to_string(&file)?);
    std::fs::write(&file, text)?;
    Ok(())
}

fn checked(w: &World, command: &str, exit: u8) -> TestResult<Value> {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(support::NOW + 3600),
    };
    let args = Args {
        kind: Some("shell".into()),
        command: Some(command.into()),
        session: Some("fresh-session".into()),
        json: true,
        ..Args::default()
    };
    let out = guard::run(&args, &env);
    assert_eq!(out.exit, exit, "{} {}", out.stdout, out.stderr);
    Ok(serde_json::from_str(&out.stdout)?)
}

fn passed(w: &World) -> TestResult {
    let answer = helpers::parity(w, "pass")?;
    let check = checked(w, "git commit -m x", 0)?;
    assert_eq!(check["decision"], "allow");
    assert_eq!(check["rules"][0]["decided"], "pass");
    assert_eq!(check["owes"], json!([]));
    assert_eq!(
        check["rules"][0]["waived"],
        row(&answer, "commit")?["flags"] == json!(["waived"])
    );
    Ok(())
}

/// Hook, check, and status must agree on both the refusal and its reason.
fn refusal(w: &World, unknown: bool) -> TestResult<String> {
    let out = hook(w, false, "fresh-session");
    let value: Value = serde_json::from_str(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    assert_eq!(specific["permissionDecision"], "deny");
    let reason = specific["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?;
    let (answer, exit) = status(w)?;
    assert_eq!(exit, 2);
    let guard = row(&answer, "commit")?;
    assert_eq!(guard["status"], "would-deny");
    assert!(guard.to_string().contains("plan.fresh"), "{guard}");
    let more = &guard["more"][0];
    assert_eq!(more["label"], "owes");
    assert_eq!(more["flags"] == json!(["unknown"]), unknown, "{more}");
    let text = more["text"].as_str().ok_or("owes")?;
    assert!(reason.contains(text), "{reason}");
    assert!(
        !reason.contains("repin") && !reason.contains("gate waive"),
        "{reason}"
    );
    let check = checked(w, "git commit -m x", 3)?;
    assert_eq!(check["decision"], "deny");
    assert_eq!(check["owes"], json!([text]));
    let rule = &check["rules"][0];
    assert_eq!(rule["decided"], "deny");
    assert_eq!(rule["effect"], "deny");
    assert_eq!(rule["owes"], check["owes"]);
    Ok(text.to_owned())
}

fn guarded() -> TestResult<World> {
    let w = ready()?;
    rule(&w.kb, "commit", FRESH)?;
    current(&w)?;
    Ok(w)
}

#[test]
fn no_run_is_unknown_and_no_plan_is_fresh() -> TestResult {
    let w = ready()?;
    rule(&w.kb, "commit", FRESH)?;
    let reason = refusal(&w, true)?;
    assert!(reason.contains("no current KB run"), "{reason}");
    current(&w)?;
    passed(&w)?;
    Ok(())
}

#[test]
fn a_moved_premise_withholds_until_it_is_adopted() -> TestResult {
    let w = guarded()?;
    set_and_advance(&w, &["decide: premise=HBR-101", "build:"])?;
    passed(&w)?;
    edit(&w)?;
    let reason = refusal(&w, false)?;
    assert!(
        reason.contains("step relies#1/decide is done but no longer holds: premise HBR-101 [moved]; next: writfold kb plan status"),
        "{reason}"
    );
    let check = checked(&w, "git commit", 3)?;
    assert_eq!(check["pointer"], "shared");
    assert_eq!(check["run"], RUN);
    let ways = &check["rules"][0]["way_past"];
    assert_eq!(ways[0]["actor"], "agent");
    assert_eq!(ways[0]["command"], "writfold kb gate run <id>");
    assert_eq!(ways[0]["record"], "runs/<run>/gates/<id>-*.json");
    assert_eq!(ways[1]["actor"], "person");
    assert_eq!(ways[1]["kind"], "adopt");
    assert_eq!(ways[1]["record"], "runs/<run>/plan/adoptions/adopt-*.json");
    assert_eq!(
        ways[1]["command"],
        "writfold kb plan repin --step S --premise ID --revision R --reason TEXT --by WHO"
    );
    let now = git(&w.kb, &["hash-object", RECORD])?;
    let adopt = PlanVerb::Repin {
        reason: "the edit keeps the finding".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        premise: Some(Selection {
            step: "relies#1/decide".into(),
            premise: "HBR-101".into(),
            revision: now.trim().into(),
        }),
    };
    let before = ways_run::snapshot(&w)?;
    assert_eq!(plan(&w, adopt)?, 0);
    // The person's way past (the ways table) leaves the file its row names.
    ways_run::leaves(
        ways[1]["command"].as_str().ok_or("adoption command")?,
        &before,
        &ways_run::snapshot(&w)?,
    )?;
    passed(&w)?;
    edit(&w)?;
    assert!(refusal(&w, false)?.contains("premise HBR-101 [adopted, moved]"));
    Ok(())
}

#[test]
fn a_gate_that_no_longer_holds_names_its_own_next() -> TestResult {
    let w = guarded()?;
    definition(&w, "unit", UNIT)?;
    set(&w, &["check: unit", "build:"])?;
    assert_eq!(check(&w, "unit")?, 0);
    advance(&w)?;
    passed(&w)?;
    helpers::put(&w.code.join("src/ledger.rs"), "pub fn moved() {}\n")?;
    let reason = refusal(&w, false)?;
    assert!(
        reason.contains("step relies#1/check is done but no longer holds: unit [stale]; next: writfold kb gate run unit"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn two_stale_steps_are_counted_and_a_missing_record_is_a_witness() -> TestResult {
    let w = guarded()?;
    set_and_advance(
        &w,
        &[
            "decide: premise=HBR-101",
            "again: premise=HBR-101",
            "build:",
        ],
    )?;
    advance(&w)?;
    edit(&w)?;
    let reason = refusal(&w, false)?;
    assert!(
        reason.contains("(and 1 more stale step; writfold kb plan status)"),
        "{reason}"
    );
    let copy = w.kb.join("ktlo/2026/hbr-101-other.md");
    std::fs::copy(w.kb.join(RECORD), &copy)?;
    let reason = refusal(&w, false)?;
    assert!(
        reason.contains("premise HBR-101 [unresolved: ambiguous]"),
        "{reason}"
    );
    std::fs::remove_file(copy)?;
    // A record that no longer resolves is a witness, as in plan status.
    std::fs::remove_file(w.kb.join(RECORD))?;
    let reason = refusal(&w, false)?;
    assert!(
        reason.contains("no longer holds: premise HBR-101 [unresolved: missing]"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn the_word_is_parsed_and_suggested() -> TestResult {
    let w = guarded()?;
    rule(&w.kb, "commit", &FRESH.replace("plan.fresh", "plan.fersh"))?;
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: Some(w.code.clone()),
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    let shown: Vec<String> = (output.shown.iter())
        .flat_map(|r| {
            r.diagnostics
                .iter()
                .map(|d| format!("{} {:?}", d.code, d.help))
        })
        .collect();
    assert!(
        shown
            .iter()
            .any(|d| d.starts_with("value.unknown") && d.contains("plan.fresh")),
        "{shown:?}"
    );
    Ok(())
}

#[test]
fn unread_listings_and_invalid_files_are_not_empty_plans_or_absent_adoptions() -> TestResult {
    let w = guarded()?;
    let dir = w.kb.join(format!("runs/{RUN}/plan"));
    std::fs::write(&dir, "not a directory")?;
    let why = refusal(&w, true)?;
    assert!(
        why.contains("plan: the directory could not be listed"),
        "{why}"
    );
    std::fs::remove_file(&dir)?;
    helpers::put(&dir.join("bad.json"), "not JSON")?;
    assert!(refusal(&w, true)?.contains("plan/bad.json"));
    std::fs::remove_file(dir.join("bad.json"))?;
    set(&w, &["decide: premise=HBR-101"])?;
    let snapshot = std::fs::read_dir(dir.join("templates"))?
        .next()
        .ok_or("template")??;
    let original = std::fs::read(snapshot.path())?;
    std::fs::write(snapshot.path(), "altered")?;
    assert!(refusal(&w, true)?.contains("snapshot of relies is missing or altered"));
    std::fs::write(snapshot.path(), original)?;
    advance(&w)?;
    let adoptions = dir.join("adoptions");
    std::fs::write(&adoptions, "not a directory")?;
    assert!(refusal(&w, true)?.contains("adoptions: the directory could not be listed"));
    std::fs::remove_file(&adoptions)?;
    helpers::put(&adoptions.join("bad.json"), "{}")?;
    assert!(refusal(&w, true)?.contains("adoptions/bad.json"));
    std::fs::remove_file(adoptions.join("bad.json"))?;
    passed(&w)?;
    Ok(())
}

#[test]
fn the_effective_directory_selects_the_plan() -> TestResult {
    use writfold_kb::seat::{self, Seat};
    const OTHER: &str = "run-20261102T090000Z-d4e5f6";
    let w = guarded()?;
    set_and_advance(&w, &["decide: premise=HBR-101"])?;
    edit(&w)?;
    let other = w.base.join("other");
    std::fs::create_dir(&other)?;
    git(&other, &["init", "-q"])?;
    let manifest = json!({"run_id": OTHER, "task":"t", "project":"harbor", "mode":"authoring",
        "created":"2026-11-02T09:00:00Z", "state":"open"});
    helpers::put(
        &w.kb.join(format!("runs/{OTHER}/manifest.json")),
        &manifest.to_string(),
    )?;
    let tree = Seat {
        session: None,
        tree: Some(other),
        witness: None,
    };
    seat::make_current(&w.kb.join(".git/writfold"), &tree, OTHER)?;
    current(&w)?;
    assert_eq!(checked(&w, "git commit", 3)?["run"], RUN);
    for command in ["cd ../other && git commit", "git -C ../other commit"] {
        let out = checked(&w, command, 0)?;
        assert_eq!(out["run"], OTHER);
        assert_eq!(out["pointer"], "tree");
    }
    let unknown = checked(&w, "git -C \"$R\" commit", 3)?;
    assert!(
        unknown["owes"].to_string().contains("a variable"),
        "{unknown}"
    );
    Ok(())
}

#[test]
fn the_same_stale_step_asks_audits_or_nudges_as_configured() -> TestResult {
    let w = guarded()?;
    set_and_advance(&w, &["decide: premise=HBR-101"])?;
    edit(&w)?;
    let why = refusal(&w, false)?;
    rule(&w.kb, "commit", &FRESH.replace("deny", "ask"))?;
    helpers::parity(&w, "ask")?;
    assert_eq!(checked(&w, "git commit", 2)?["owes"], json!([why]));
    rule(
        &w.kb,
        "commit",
        &format!("{FRESH}mode = \"audit\"\naudit_until = \"2099-12-31\"\n"),
    )?;
    let audit = checked(&w, "git commit", 0)?;
    assert_eq!(audit["rules"][0]["decided"], "deny");
    assert_eq!(audit["rules"][0]["effect"], "pass");
    assert_eq!(audit["owes"], json!([why]));
    assert!(hook(&w, false, "audit-fresh").stdout.is_empty());
    rule(
        &w.kb,
        "finish",
        &helpers::STOP.replace("step.met", "plan.fresh"),
    )?;
    assert_eq!(row(&status(&w)?.0, "finish")?["status"], "would-nudge");
    let first = hook(&w, true, "stop-fresh");
    assert!(first.stdout.contains(&why), "{}", first.stdout);
    assert!(hook(&w, true, "stop-fresh").stdout.is_empty());
    Ok(())
}
