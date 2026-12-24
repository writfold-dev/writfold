//! The receiver's base (#507, `docs/rfcs/2026-12-18-gate-change-base.md`,
//! second slice): `handoff check --base REV` names the base the receiver
//! measures from. A required gate that declares a base is accepted only when
//! its receipt was made at the merge base of REV and the candidate; another
//! base is refused as `base-differs`. Without the flag nothing changes.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// A repository gate that declares `base = "target"`, required by the
/// policy. `target` is the first commit and `other` is the candidate itself.
fn setup() -> TestResult<World> {
    let w = world(&[])?;
    put(
        &w.code.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nbase = \"target\"\nargv = [\"sh\", \"-c\", \"true\", \"sh\", \"{base}\"]\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n",
    )?;
    put(
        &w.code.join(".writfold/handoff.toml"),
        "schema = \"writfold-handoff/1\"\nrequired = [\"unit\"]\n",
    )?;
    git(&w.code, &["add", ".writfold"])?;
    git(&w.code, &["commit", "-qm", "approved policy"])?;
    git(&w.code, &["branch", "target", "HEAD~2"])?;
    git(&w.code, &["branch", "other", "HEAD"])?;
    Ok(w)
}

fn run(w: &World, base: Option<&str>) -> TestResult {
    let mut req = w.request(Verb::Gate(GateVerb::Run {
        about: Vec::new(),
        id: "unit".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: base.map(str::to_owned),
    }));
    req.now = Some(NOW + 60);
    let (text, exit) = w.run(&req)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

fn check(w: &World, base: Option<&str>) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Handoff {
        about: Vec::new(),
        policy: "HEAD".into(),
        candidate: "HEAD".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        base: base.map(str::to_owned),
    });
    req.now = Some(NOW + 120);
    w.run(&req)
}

#[test]
fn a_receipt_from_the_receivers_base_is_accepted_and_another_is_refused() -> TestResult {
    let w = setup()?;
    run(&w, None)?; // at the declared base, `target`
    let target = git(&w.code, &["rev-parse", "HEAD~2"])?;

    let (text, exit) = check(&w, Some("target"))?;
    assert_ne!(exit, 3, "{text}");
    assert!(text.contains("handoff unit [accepted]"), "{text}");
    assert!(
        text.contains(&format!("base: target@{}", &target[..12])),
        "{text}"
    );

    let (text, exit) = check(&w, Some("other"))?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("handoff unit [refused] base-differs"),
        "{text}"
    );

    // Run again from the receiver's base: the newest receipt is the receiver's.
    run(&w, Some("other"))?;
    let (text, _) = check(&w, Some("other"))?;
    assert!(text.contains("handoff unit [accepted]"), "{text}");
    Ok(())
}

#[test]
fn without_a_receiver_base_the_check_answers_as_before() -> TestResult {
    let w = setup()?;
    run(&w, None)?;
    let (text, _) = check(&w, None)?;
    assert!(text.contains("handoff unit [accepted]"), "{text}");
    assert!(!text.contains("base:"), "{text}");
    Ok(())
}

#[test]
fn a_receiver_base_that_does_not_resolve_refuses_before_judging() -> TestResult {
    let w = setup()?;
    run(&w, None)?;
    let mut req = w.request(Verb::Handoff {
        about: Vec::new(),
        policy: "HEAD".into(),
        candidate: "HEAD".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        base: Some("nope".into()),
    });
    req.now = Some(NOW + 120);
    let refused = match w.run(&req) {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => format!("{e:?}"),
    };
    assert!(
        refused.contains("does not resolve to one commit here (unknown revision)"),
        "{refused}"
    );
    Ok(())
}
