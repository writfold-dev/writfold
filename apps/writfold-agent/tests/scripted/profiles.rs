//! Spawn by profile end to end (#531): `spawn reviewer` is `agent prepare`
//! in process. A declared profile whose need is not met is refused with
//! prepare's own words and its next step; a prepared one starts a child
//! with the profile's instructions and returns the host's manifest line; an
//! undeclared name is a plain spawn.
use super::*;

const TOOL: &str = "schema = \"writfold-tool/1\"\nid = \"repo.read\"\n";
const SKILL: &str = "schema = \"writfold-skill/1\"\nid = \"verify-claims\"\ntools = [\"repo.read\"]\nplan = \"claims-review\"\ninstructions = \"Check each claim.\\n\"\n";
const PLAN: &str = "schema = \"writfold-plan/1\"\nname = \"claims-review\"\nsteps = [\n  \"review: deliver:pr-comment\",\n]\n";
const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"false\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n";
const SPAWNS: &str = r#"{"prompt": "Get it reviewed.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "reviewer", "args": "Review PR 42."}}],
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "stranger", "args": "Just read."}}],
  [{"text": "Both answered."}, "done"]
 ]}"#;

fn agent_toml(extra: &str) -> String {
    format!(
        "schema = \"writfold-agent-profile/2\"\nid = \"reviewer\"\nskills = [\"verify-claims\"]\ntools = [\"repo.read\"]\n{extra}instructions = \"Review only the supplied change.\"\n"
    )
}

pub(super) fn profiled(name: &str, extra: &str) -> TestResult<(Dir, PathBuf, String)> {
    profiled_in(name, extra, None)
}

/// As [`profiled`], with a delivery mode filed before the plan is used, so
/// the policy pin already holds it.
fn profiled_in(name: &str, extra: &str, mode: Option<&str>) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    if let Some(mode) = mode {
        put(&kb.join(".writfold/deliveries/pr-comment.toml"), mode)?;
    }
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    put(&kb.join(".writfold/tools/repo.read.toml"), TOOL)?;
    put(&kb.join(".writfold/skills/verify-claims.toml"), SKILL)?;
    put(&kb.join(".writfold/plans/claims-review.toml"), PLAN)?;
    put(&kb.join(".writfold/gates/unit.toml"), GATE)?;
    put(
        &kb.join(".writfold/agents/reviewer.toml"),
        &agent_toml(extra),
    )?;
    put(&script_of(&kb), SPAWNS)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "profiles"])?;
    let out = writfold_app::kb::main(
        &["plan", "use", "claims-review", "--run", &run].map(str::to_owned),
        kb.clone(),
    );
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    Ok((dir, kb, run))
}

#[test]
fn a_declared_profile_that_prepare_refuses_is_the_spawns_refusal_with_its_next_step() -> TestResult
{
    let (_dir, kb, run) = profiled("refused", "needs = [\"unit\"]\n")?;
    let (text, code) = agent(&kb, &run, "s-refused")?;
    assert_eq!(code, 0, "{text}");
    in_order(
        &text,
        &[
            "● Spawn(reviewer)",
            "refused at subagent-start",
            "agent reviewer needs gate unit",
            "next:",
            "● Spawn(stranger)",
        ],
    );
    Ok(())
}

#[test]
fn a_prepared_profile_starts_a_child_and_records_its_invocation() -> TestResult {
    let (_dir, kb, run) = profiled("prepared", "fuel = 4\n")?;
    let (text, code) = agent(&kb, &run, "s-prepared")?;
    assert_eq!(code, 0, "{text}");
    in_order(
        &text,
        &["● Spawn(reviewer)", "● Spawn(stranger)", "▸ Both answered."],
    );
    assert!(!text.contains("refused"), "{text}");
    // `agent prepare` ran in process, once, for the declared profile only.
    let invocations = kb
        .join(writfold_kb::runs::dir_of(&kb, &run))
        .join("invocations");
    assert_eq!(std::fs::read_dir(invocations)?.count(), 1);
    Ok(())
}

const SPEAKING: &str = r#"{"prompt": "Get it reviewed.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "reviewer", "args": "Review PR 42."}}],
  [{"text": "Answered."}, "done"]
 ],
 "children": {"1": [[{"text": "Two claims hold; one does not."}, "done"]]}}"#;

const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"pr-comment\"\nchecks = [\"invocation.bound\"]\nagent = \"reviewer\"\n";

#[test]
fn a_report_is_bound_to_its_invocation_where_a_mode_asks_for_it() -> TestResult {
    let (_dir, kb, run) = profiled_in("bound", "fuel = 4\n", Some(MODE))?;
    put(&script_of(&kb), SPEAKING)?;
    let (text, code) = agent(&kb, &run, "s-bound")?;
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("could not be bound"), "{text}");
    // One candidate, of the mode, naming the one invocation prepared.
    let candidates = kb
        .join(writfold_kb::runs::dir_of(&kb, &run))
        .join("deliveries");
    let found: Vec<_> = std::fs::read_dir(&candidates)?.flatten().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    let invocation = std::fs::read_dir(
        kb.join(writfold_kb::runs::dir_of(&kb, &run))
            .join("invocations"),
    )?
    .flatten()
    .next()
    .map(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .trim_end_matches(".json")
            .to_owned()
    })
    .ok_or("no invocation")?;
    let manifest = std::fs::read_to_string(found[0].path().join("delivery.json"))?;
    assert!(manifest.contains(&invocation), "{manifest}");
    assert!(manifest.contains("pr-comment"), "{manifest}");
    let bytes = std::fs::read_dir(found[0].path())?
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .any(|text| {
            text == "Two claims hold; one does not.\n" || text == "Two claims hold; one does not."
        });
    assert!(bytes, "the child's own words are the candidate's bytes");
    Ok(())
}

#[test]
fn no_mode_for_the_profile_requires_and_records_nothing() -> TestResult {
    let (_dir, kb, run) = profiled("unbound", "fuel = 4\n")?;
    let (text, code) = agent(&kb, &run, "s-unbound")?;
    assert_eq!(code, 0, "{text}");
    assert!(
        !kb.join(writfold_kb::runs::dir_of(&kb, &run))
            .join("deliveries")
            .exists()
    );
    Ok(())
}

#[test]
fn two_modes_for_one_profile_refuse_the_return_naming_both() -> TestResult {
    let (_dir, kb, run) = profiled_in("two-modes", "fuel = 4\n", Some(MODE))?;
    put(
        &kb.join(".writfold/deliveries/second.toml"),
        &MODE.replace("pr-comment", "second"),
    )?;
    put(&script_of(&kb), SPEAKING)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "second mode"])?;
    let (text, _) = agent(&kb, &run, "s-two")?;
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("pr-comment, second all list invocation.bound"),
        "{text}"
    );
    assert!(
        !kb.join(writfold_kb::runs::dir_of(&kb, &run))
            .join("deliveries")
            .exists()
    );
    Ok(())
}

#[test]
fn a_profiles_skills_are_the_childs_own_loads_in_the_ledger() -> TestResult {
    let (_dir, kb, run) = profiled("own-skill", "fuel = 4\n")?;
    put(&script_of(&kb), SPEAKING)?;
    let (text, code) = agent(&kb, &run, "s-own")?;
    assert_eq!(code, 0, "{text}");
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-own.jsonl"))?;
    let loads: Vec<serde_json::Value> = ledger
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .filter(|row: &serde_json::Value| {
            row["kind"] == "skill" && row["subject"] == "verify-claims"
        })
        .collect();
    assert_eq!(loads.len(), 1, "{ledger}");
    assert_eq!(loads[0]["actor"], "main/reviewer", "{ledger}");
    assert_eq!(loads[0]["actor_type"], "worker", "{ledger}");
    Ok(())
}

const MODE_ATTESTED: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"pr-comment\"\nchecks = [\"invocation.bound\"]\nagent = \"reviewer\"\nattest = [\"report.read\"]\n";

#[test]
fn the_modes_checks_run_over_the_report_and_what_is_unmet_is_told_not_withheld() -> TestResult {
    // The mode's checks all pass: nothing is added to the report.
    let (_dir, kb, run) = profiled_in("ready", "fuel = 4\n", Some(MODE))?;
    put(&script_of(&kb), SPEAKING)?;
    let (text, _) = agent(&kb, &run, "s-ready")?;
    assert!(
        !text.contains("not ready under its delivery mode"),
        "{text}"
    );
    // A person's attestation is still owed: the report arrives with that said.
    let (_dir, kb, run) = profiled_in("owed", "fuel = 4\n", Some(MODE_ATTESTED))?;
    put(&script_of(&kb), SPEAKING)?;
    let (text, code) = agent(&kb, &run, "s-owed")?;
    assert_eq!(code, 0, "{text}");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("ready=0") && flat.contains("open=1"),
        "{text}"
    );
    assert!(!text.contains("refused at subagent-return"), "{text}");
    assert!(flat.contains("Answered."), "{text}");
    Ok(())
}

const NAMED: &str = r#"{"prompt": "Get it reviewed.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "stranger", "args": "{\"task\": \"Look.\", \"declared\": true}"}}],
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "reviewer", "args": "{\"task\": \"Review PR 42.\", \"declared\": true}"}}],
  [{"text": "Answered."}, "done"]
 ],
 "children": {"1": [[{"text": "Two claims hold."}, "done"]]}}"#;

/// #915: the profile is in the repository the session works in, not in the
/// KB. A spawn that names it starts it, and one that names a profile no file
/// declares starts nothing and says what is declared.
#[test]
fn a_repositorys_profile_is_spawned_and_an_undeclared_one_starts_nothing() -> TestResult {
    let (_dir, kb, run) = world("repo-profile")?;
    for rule in ["guidelines-first", "look-it-up"] {
        std::fs::remove_file(kb.join(format!(".writfold/guards/{rule}.toml")))?;
    }
    put(
        &kb.join(".writfold/plans/claims-review.toml"),
        &PLAN.replace("deliver:pr-comment", "unit"),
    )?;
    put(&kb.join(".writfold/gates/unit.toml"), GATE)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "plan"])?;
    let app = kb.with_file_name("app");
    put(&app.join(".writfold/tools/repo.read.toml"), TOOL)?;
    put(&app.join(".writfold/skills/verify-claims.toml"), SKILL)?;
    put(
        &app.join(".writfold/agents/reviewer.toml"),
        &agent_toml("fuel = 4\n"),
    )?;
    git(&app, &["init", "-q"])?;
    git(&app, &["add", "-A"])?;
    git(&app, &["commit", "-q", "-m", "profiles"])?;
    let words = ["plan", "use", "claims-review", "--run", &run].map(str::to_owned);
    let out = writfold_app::kb::main(&words, kb.clone());
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    put(&script_of(&kb), NAMED)?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&app)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-repo", "--script"])
        .arg(script_of(&kb))
        .output()?;
    let text = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    in_order(
        &text,
        &[
            "● Spawn(stranger)",
            "no profile stranger is declared; declared: reviewer",
            "next: spawn with `name`",
            "● Spawn(reviewer)",
            "▸ Answered.",
        ],
    );
    let journal = std::fs::read_to_string(kb.join(".git/writfold/journal/session-s-repo.jsonl"))?;
    assert!(journal.contains("Two claims hold."), "{journal}");
    assert!(
        journal.contains("verify-claims"),
        "the profile's rows: {journal}"
    );
    let invocations = kb
        .join(writfold_kb::runs::dir_of(&kb, &run))
        .join("invocations");
    assert_eq!(std::fs::read_dir(invocations)?.count(), 1);
    Ok(())
}

const LOOKER: &str = "schema = \"writfold-agent-profile/2\"\nid = \"looker\"\ntools = [\"kb\"]\nfuel = 12\ninstructions = \"Look only.\"\n";
const LOOKS: &str = r#"{"prompt": "Look.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "looker", "args": "Look."}}],
  [{"text": "Looked."}, "done"]
 ],
 "children": {"1": [
  [{"call": {"tool": "kb", "kind": "kb", "subject": "status T-1 --set done"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "resume RUN --here"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "delta --mark looked"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "stale --record"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "status T-1"}}],
  [{"text": "Done looking."}, "done"]
 ]}}"#;

/// #1556: the `kb` read grant covers no verb that writes.
#[test]
fn a_child_with_the_kb_read_grant_alone_writes_nothing_into_the_kb() -> TestResult {
    let (_dir, kb, run) = profiled("looker", "fuel = 4\n")?;
    put(
        &kb.join(".writfold/tools/kb.toml"),
        "schema = \"writfold-tool/1\"\nid = \"kb\"\n",
    )?;
    put(&kb.join(".writfold/agents/looker.toml"), LOOKER)?;
    let ticket = [
        "record", "ticket", "T-1", "--title", "probe", "--status", "todo",
    ];
    let out = writfold_app::kb::main(&ticket.map(str::to_owned), kb.clone());
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    put(&script_of(&kb), &LOOKS.replace("RUN", &run))?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "looker"])?;
    let (text, code) = agent(&kb, &run, "s-looks")?;
    assert_eq!(code, 0, "{text}");
    let journal = std::fs::read_to_string(kb.join(".git/writfold/journal/session-s-looks.jsonl"))?;
    let how: Vec<String> = (journal.lines())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|row| row["released"]["agent"] == 1)
        .filter_map(|row| row["released"]["how"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        how,
        ["refused", "refused", "refused", "refused", "ok"],
        "{journal}"
    );
    let changed = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["status", "--porcelain", "--", "ktlo"])
        .output()?;
    assert!(changed.stdout.is_empty(), "{journal}");
    assert!(!kb.join(".git/writfold/marks/looked.json").exists());
    Ok(())
}
