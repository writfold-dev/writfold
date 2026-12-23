//! What a spawn of a declared profile costs at `subagent-start`, with
//! Core's policy judging it (#532): `agent prepare` in process. The budget
//! is p95 20 ms; it binds in a release build, and a debug build prints.
use super::*;
use std::time::{Duration, Instant};

const TOOL: &str = "schema = \"writfold-tool/1\"\nid = \"repo.read\"\n";
const SKILL: &str = "schema = \"writfold-skill/1\"\nid = \"verify-claims\"\ntools = [\"repo.read\"]\nplan = \"claims-review\"\ninstructions = \"Check each claim.\\n\"\n";
const PLAN: &str = "schema = \"writfold-plan/1\"\nname = \"claims-review\"\nsteps = [\n  \"review: deliver:pr-comment\",\n]\n";
const AGENT: &str = "schema = \"writfold-agent-profile/2\"\nid = \"reviewer\"\nskills = [\"verify-claims\"]\ntools = [\"repo.read\"]\ninstructions = \"Review only the supplied change.\"\n";

fn put(at: &Path, file: &str, text: &str) -> TestResult {
    let path = at.join(file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(std::fs::write(path, text)?)
}

fn git(at: &Path, args: &[&str]) -> TestResult {
    let done = Process::new("git")
        .arg("-C")
        .arg(at)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .status()?;
    done.success()
        .then_some(())
        .ok_or_else(|| "git failed".into())
}

#[test]
fn a_declared_profile_is_prepared_at_subagent_start_within_the_budget() -> TestResult {
    let (_guard, at) = kb("starts")?;
    put(&at, ".writfold/tools/repo.read.toml", TOOL)?;
    put(&at, ".writfold/skills/verify-claims.toml", SKILL)?;
    put(&at, ".writfold/plans/claims-review.toml", PLAN)?;
    put(&at, ".writfold/agents/reviewer.toml", AGENT)?;
    git(&at, &["add", "-A"])?;
    git(&at, &["commit", "-qm", "profiles"])?;
    let new_run = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "review",
        "--note",
        "start",
    ];
    let out = writfold_app::kb::main(&new_run.map(str::to_owned), at.clone());
    let run = (out.stdout.split_whitespace().nth(1))
        .filter(|id| id.starts_with("run-"))
        .ok_or("no run")?
        .to_owned();
    let used = ["plan", "use", "claims-review", "--run", &run].map(str::to_owned);
    assert_eq!(writfold_app::kb::main(&used, at.clone()).code, 0);
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    policy.run = Some(run);
    let mut took: Vec<Duration> = Vec::new();
    for n in 0..20u64 {
        let mut spawn = call(n, "spawn", Kind::Spawn, "reviewer");
        spawn.args = "Review PR 42.".into();
        let began = Instant::now();
        let verdict = ask(&mut policy, Site::SubagentStart, &spawn);
        took.push(began.elapsed());
        assert_eq!(verdict.decision, Decision::Pass, "{}", verdict.reason);
    }
    took.sort();
    let p95 = took[took.len() * 95 / 100];
    eprintln!(
        "subagent-start, Core judged: p50 {:?} p95 {p95:?}",
        took[took.len() / 2]
    );
    if !cfg!(debug_assertions) {
        assert!(p95 <= Duration::from_millis(20), "p95 {p95:?} over 20 ms");
    }
    Ok(())
}
