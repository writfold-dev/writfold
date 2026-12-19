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
        "schema = \"writfold-agent-profile/1\"\nid = \"reviewer\"\nskills = [\"verify-claims\"]\ntools = [\"repo.read\"]\n{extra}instructions = \"Review only the supplied change.\"\n"
    )
}

fn profiled(name: &str, extra: &str) -> TestResult<(PathBuf, String)> {
    let (kb, run) = world(name)?;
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
    Ok((kb, run))
}

#[test]
fn a_declared_profile_that_prepare_refuses_is_the_spawns_refusal_with_its_next_step() -> TestResult
{
    let (kb, run) = profiled("refused", "needs = [\"unit\"]\n")?;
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
    let (kb, run) = profiled("prepared", "fuel = 4\n")?;
    let (text, code) = agent(&kb, &run, "s-prepared")?;
    assert_eq!(code, 0, "{text}");
    in_order(
        &text,
        &["● Spawn(reviewer)", "● Spawn(stranger)", "● Both answered."],
    );
    assert!(!text.contains("refused"), "{text}");
    // `agent prepare` ran in process, once, for the declared profile only.
    let invocations = kb.join("runs").join(&run).join("invocations");
    assert_eq!(std::fs::read_dir(invocations)?.count(), 1);
    Ok(())
}
