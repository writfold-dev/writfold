//! Core's policy at the harness sites: parity with `writfold kb guard
//! check`, the pin, escalation, a ledger that cannot be written, and the
//! friction of each site measured in this fixture.
use super::*;
use std::process::Command as Process;
use writfold_harness::site::{Origin, Ruling};
use writfold_harness::{id::AgentId, id::CallId, tool::Coverage, tool::Kind};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::hook::HookEnv;

mod audit_ends;
mod author;
mod child_stop;
mod cut_in_turn;
mod cuts;
mod deliver;
mod edit_first_look;
mod ends;
mod followed_parity;
mod goal;
mod held_open;
mod look_not_read;
mod lookup;
mod members;
mod operator_load;
mod owed_once;
mod request;
mod rewind;
mod settle;
mod shell_written;
mod sites_whole;
mod skill_bytes;
mod skills;
mod starts;
mod stop_scope;
mod stops;
mod turns_goal;
mod withhold;
mod witnesses;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const READ_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"guidelines-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"src/**\"]\nrequire = [\"saw:file.read:docs/rust.md\"]\naction = \"deny\"\n";
const NO_PUSH: &str = "schema = \"writfold-guard-rule/1\"\nid = \"no-push\"\nevent = \"pre-tool-use\"\ncommands = [\"writfold kb gate\"]\nrequire = [\"never\"]\naction = \"deny\"\n";

fn kb(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let at = writfold_runtime::testdir::Dir::new(&format!("policy-{name}"))?;
    std::fs::create_dir_all(at.join("inventory/assets"))?;
    std::fs::create_dir_all(at.join(".writfold/guards"))?;
    std::fs::create_dir_all(at.join("src"))?;
    std::fs::write(at.join("src/a.rs"), "fn a() {}\n")?;
    std::fs::write(
        at.join(".writfold/guards/guidelines-first.toml"),
        READ_FIRST,
    )?;
    std::fs::write(at.join(".writfold/guards/no-push.toml"), NO_PUSH)?;
    let ok = Process::new("git")
        .arg("-C")
        .arg(at.path())
        .args(["init", "-q"])
        .status()?;
    if !ok.success() {
        return Err("git init failed".into());
    }
    let canon = std::fs::canonicalize(&at)?;
    indexed(&canon)?;
    Ok((at, canon))
}

/// Build the index of the KB at `at`: the session-start hook waits only so
/// long for the brief, and a first build can pass that on a busy disk
/// (#1101).
fn indexed(at: &std::path::Path) -> TestResult {
    writfold_kb::run(&writfold_kb::Request {
        verb: writfold_kb::Verb::IndexRebuild,
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    })?;
    Ok(())
}

fn call(id: u64, tool: &str, kind: Kind, subject: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: String::new(),
    }
}

fn ask(policy: &mut CorePolicy, site: Site, call: &Call) -> Verdict {
    policy.consult(Asked {
        site,
        agent: AgentId::MAIN,
        call: Some(call),
        outcome: None,
        said: None,
    })
}

/// `writfold kb guard check` for the same event, under the same posture.
fn checked(at: &Path, kind: &str, subject: &str, tool: &str) -> Decision {
    let mut args = Args {
        kind: Some(kind.into()),
        tool: Some(tool.into()),
        cwd: Some(at.display().to_string()),
        session: Some("s1".into()),
        posture: Some("deny".into()),
        ..Args::default()
    };
    match kind {
        "shell" => args.command = Some(subject.into()),
        _ => args.path = Some(subject.into()),
    }
    let env = HookEnv {
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        now: None,
        home: None,
    };
    match check(&args, &env).exit {
        0 => Decision::Pass,
        2 => Decision::Ask,
        _ => Decision::Deny,
    }
}

#[test]
fn every_decision_equals_guard_check_for_the_same_event() -> TestResult {
    let (_dir, at) = kb("parity")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let cases = [
        ("read", Kind::Read, "src/a.rs", "file.read"),
        ("read", Kind::Read, "docs/none.md", "file.read"),
        ("kb", Kind::Kb, "gate run unit", "shell"),
        ("kb", Kind::Kb, "find config", "shell"),
    ];
    for (n, (tool, kind, subject, event_kind)) in cases.into_iter().enumerate() {
        let asked = call(u64::try_from(n)?, tool, kind, subject);
        let ours = ask(&mut policy, Site::PreTool, &asked).decision;
        let line = match kind {
            Kind::Kb => site_event::kb_command(subject),
            _ => subject.to_owned(),
        };
        assert_eq!(
            ours,
            checked(&at, event_kind, &line, tool),
            "{tool} {subject}"
        );
    }
    Ok(())
}

#[test]
fn something_owed_becomes_a_question_after_the_limit_and_a_rule_never_does() -> TestResult {
    let (_dir, at) = kb("escalate")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let read = call(1, "read", Kind::Read, "src/a.rs");
    let gate = call(2, "kb", Kind::Kb, "gate run unit");
    let shown: Vec<Ruling> = (0..=LIMIT)
        .map(|_| ask(&mut policy, Site::PreTool, &read).decision)
        .collect();
    assert_eq!(
        shown,
        [Ruling::Deny, Ruling::Deny, Ruling::Ask(Origin::Owed)]
    );
    let ruled: Vec<Decision> = (0..=LIMIT + 2)
        .map(|_| ask(&mut policy, Site::PreTool, &gate).decision.word())
        .collect();
    assert!(ruled.iter().all(|d| *d == Decision::Deny), "{ruled:?}");
    Ok(())
}

#[test]
fn a_policy_change_during_the_session_stops_dispatch_and_names_it() -> TestResult {
    let (_dir, at) = kb("pin")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let lookup = call(1, "kb", Kind::Kb, "find config");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lookup).decision,
        Decision::Pass
    );
    std::fs::write(at.join(".writfold/guards.toml"), "posture = \"open\"\n")?;
    let refused = ask(&mut policy, Site::PreTool, &lookup);
    assert_eq!(refused.decision, Decision::Deny);
    assert!(
        refused.reason.contains("guards.toml was added"),
        "{}",
        refused.reason
    );
    Ok(())
}

fn returned(policy: &mut CorePolicy, read: &Call, coverage: Coverage) -> Verdict {
    let outcome = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: writfold_harness::tool::Status::Ok,
        text: String::new(),
        receipt: writfold_harness::tool::Receipt {
            record: None,
            source: None,
            coverage,
            lines: None,
        },
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(read),
        outcome: Some(&outcome),
        said: None,
    })
}

#[test]
fn a_read_of_unknown_coverage_never_meets_a_saw_requirement() -> TestResult {
    let (_dir, at) = kb("saw")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# Rust\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let code = call(1, "read", Kind::Read, "src/a.rs");
    let guide = call(2, "read", Kind::Read, "docs/rust.md");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Deny
    );
    assert!(
        returned(&mut policy, &guide, Coverage::Unknown)
            .record
            .is_some()
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Deny
    );
    returned(&mut policy, &guide, Coverage::Whole);
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn a_search_result_never_meets_a_saw_requirement_even_when_it_covers_the_path() -> TestResult {
    let (_dir, at) = kb("search-saw")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# Rust\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let code = call(1, "read", Kind::Read, "src/a.rs");
    // A complete search of the very file the rule names.
    let mut search = call(2, "search", Kind::Read, "Rust");
    search.args = r#"{"path":"docs/rust.md"}"#.into();
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Deny
    );
    returned(&mut policy, &search, Coverage::Whole);
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Deny,
        "a search is not a read of the file"
    );
    Ok(())
}

#[test]
fn a_ledger_that_cannot_be_written_withholds_the_result() -> TestResult {
    let (_dir, at) = kb("held")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    std::fs::create_dir_all(at.join(".git/writfold"))?;
    // A directory where the session's ledger file must go.
    std::fs::create_dir_all(at.join(".git/writfold/sessions/s1.jsonl"))?;
    let done = ask(
        &mut policy,
        Site::PostTool,
        &call(1, "read", Kind::Read, "src/a.rs"),
    );
    assert_eq!(done.decision, Decision::Deny);
    assert!(done.reason.contains("s1.jsonl"), "{}", done.reason);
    Ok(())
}

/// The `pct`th percentile of `site`'s timings from `from` on, in
/// microseconds.
fn percentile(policy: &CorePolicy, site: Site, from: usize, pct: usize) -> u128 {
    let mut all: Vec<u128> = (policy.timings.iter().skip(from))
        .filter(|(s, _)| *s == site)
        .map(|(_, t)| *t)
        .collect();
    all.sort_unstable();
    let at = all.len().saturating_mul(pct) / 100;
    all.get(at.min(all.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0)
}

/// The median and p95 of `site`'s timings from `from` on.
fn spread(policy: &CorePolicy, site: Site, from: usize) -> (u128, u128) {
    (
        percentile(policy, site, from, 50),
        percentile(policy, site, from, 95),
    )
}

/// Samples per site: enough that the p95 is not the second-largest of a
/// handful.
const SAMPLES: u64 = 200;

/// The friction budget of the direction RFC, measured here. Printed for
/// the record; asserted only far above the budget, since a shared machine
/// is noisy.
#[test]
fn friction_at_each_site_is_measured() -> TestResult {
    let (_dir, at) = kb("friction")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    for n in 0..SAMPLES {
        ask(
            &mut policy,
            Site::PreTool,
            &call(n, "kb", Kind::Kb, "find config"),
        );
    }
    let unmatched = spread(&policy, Site::PreTool, 0);
    let from = policy.timings.len();
    for n in 0..SAMPLES {
        ask(
            &mut policy,
            Site::PreTool,
            &call(n, "read", Kind::Read, "src/a.rs"),
        );
    }
    let judged = spread(&policy, Site::PreTool, from);
    for n in 0..SAMPLES {
        ask(
            &mut policy,
            Site::PostTool,
            &call(n, "read", Kind::Read, "docs/x.md"),
        );
        policy.consult(Asked {
            site: Site::Stop,
            agent: AgentId::MAIN,
            call: None,
            outcome: None,
            said: None,
        });
    }
    let (post, stop) = (
        spread(&policy, Site::PostTool, 0),
        spread(&policy, Site::Stop, 0),
    );
    println!(
        "friction (p50, p95) µs: pre-tool unmatched {unmatched:?}, judged {judged:?}, post-tool {post:?}, stop {stop:?}"
    );
    // The latency budget is held by the release's timing step on a quiet
    // host. Here, beside other work, a p95 is judged against this run's own
    // typical answer: a site whose tail is far out of line with its p50 is
    // a fault, a machine that is slow all over is not.
    let worst = [unmatched.1, judged.1, post.1, stop.1];
    let typical = [unmatched.0, judged.0, post.0, stop.0]
        .into_iter()
        .max()
        .unwrap_or(0);
    let bound = typical.saturating_mul(50).max(500_000);
    assert!(
        worst.iter().all(|t| *t < bound),
        "p95 {worst:?} µs past {bound} µs (p50s up to {typical} µs)"
    );
    Ok(())
}
