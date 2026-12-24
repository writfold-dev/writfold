//! #110: both clones wrote against the same revision. Git can merge their
//! distinct done files into a closed prefix that no single writer could make.
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;
#[path = "plan_revision_merge/windows.rs"]
mod windows;

use helpers::{CLEAN, RUN, advance, call, check, deliver, fixture, met, prepare, put, set, status};
use serde_json::Value;
use support::{NOW, TestResult, World, git};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::error::KbError;
use writfold_kb::plan::PlanVerb;

fn success((text, exit): (String, u8)) -> String {
    assert_eq!(exit, 0, "{text}");
    text
}

fn revise(w: &World, first: &str, second: &str) -> TestResult {
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    request.json = true;
    let answer: Value = serde_json::from_str(&success(w.run(&request)?))?;
    let parent = answer["trailer"]["parent"].as_str().ok_or("plan parent")?;
    let verb = PlanVerb::Revise {
        run: RUN.into(),
        repo: Some(w.code.clone()),
        parent: parent.into(),
        steps: vec![format!("change#1/{first}"), format!("change#1/{second}")],
        reason: "swap the remaining steps".into(),
        by: "owner".into(),
    };
    success(call(w, Verb::Plan(verb))?);
    Ok(())
}

fn commit(w: &World, message: &str) -> TestResult {
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// Leave the parent current here; splice a child before it in the clone.
fn diverge(w: &World) -> TestResult<World> {
    commit(w, "shared revision")?;
    git(&w.base, &["clone", "-q", "kb", "other/kb"])?;
    let other = World {
        base: w.base.join("other"),
        kb: w.base.join("other/kb"),
        code: w.code.clone(),
        dir: None,
    };
    let splice = PlanVerb::Use {
        template: "extra".into(),
        again: false,
        run: Some(RUN.into()),
        repo: Some(other.code.clone()),
    };
    success(call(&other, Verb::Plan(splice))?);
    Ok(other)
}

fn merge(w: &World, other: &World) -> TestResult {
    commit(w, "close parent")?;
    commit(other, "splice and close child")?;
    git(
        &w.kb,
        &[
            "pull",
            "-q",
            "--no-rebase",
            "--no-edit",
            "../other/kb",
            "main",
        ],
    )?;
    Ok(())
}

fn attempt(w: &World, verb: PlanVerb) -> TestResult<(String, u8)> {
    match writfold_kb::run(&w.request(Verb::Plan(verb))) {
        Ok(out) => Ok((out.text, out.exit)),
        Err(KbError::Refused(why)) => Ok((why, 3)),
        Err(other) => Err(other.into()),
    }
}

fn unresolved(w: &World) -> TestResult {
    let run = Some(RUN.into());
    let repo = Some(w.code.clone());
    let status = PlanVerb::Status {
        run: run.clone(),
        repo: repo.clone(),
        gates: true,
    };
    let (read, status_exit) = attempt(w, status)?;
    let (write, advance_exit) = attempt(
        w,
        PlanVerb::Advance {
            about: Vec::new(),
            run,
            repo,
        },
    )?;
    assert_eq!(
        (status_exit, advance_exit),
        (3, 3),
        "status: {read}\nadvance: {write}"
    );
    for text in [read, write] {
        assert!(text.contains("revision"), "{text}");
        for claim in [
            "[current]",
            "[satisfied]",
            "plan complete",
            "summary=complete",
            "next: writfold kb plan advance",
        ] {
            assert!(!text.contains(claim), "{text}");
        }
    }
    assert_eq!(git(&w.kb, &["status", "--porcelain"])?, "");
    Ok(())
}

fn deliveries(child: &str) -> TestResult<(World, World, String)> {
    let w = fixture()?;
    put(
        &w,
        ".writfold/plans/extra.toml",
        &format!("schema = \"writfold-plan/1\"\nname = \"extra\"\nsteps = [\"child: {child}\"]\n"),
    )?;
    success(set(&w, "change")?);
    revise(&w, "deliver", "implement")?;
    let id = prepare(&w, "pr-comment", CLEAN, NOW - 300)?;
    success(check(&w, &id, NOW - 240)?);
    let other = diverge(&w)?;
    Ok((w, other, id))
}

#[test]
fn one_candidate_cannot_bind_both_merged_done_steps() -> TestResult {
    let (w, other, id) = deliveries("deliver:pr-comment")?;
    success(advance(&w)?);
    success(advance(&other)?);
    let payload = format!("runs/{RUN}/deliveries/{id}/candidate.md");
    for (clone, step) in [(&w, "deliver"), (&other, "child")] {
        assert_eq!(met(clone, step, "deliver:pr-comment")?["evidence"], payload);
    }
    merge(&w, &other)?;
    unresolved(&w)
}

#[test]
fn distinct_candidates_with_identical_bytes_and_a_post_are_not_a_double_binding() -> TestResult {
    let (w, other, child) = deliveries("deliver:pr-comment posted:pr-comment")?;
    let posted = DeliverVerb::Posted {
        candidate: Some(child.clone()),
        reference: "https://github.com/acme/harbor/pull/42#issuecomment-1".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        mode: None,
    };
    success(deliver(&other, posted, NOW - 180)?);
    success(advance(&other)?);
    let parent = prepare(&w, "pr-comment", CLEAN, NOW - 120)?;
    assert_ne!(parent, child);
    success(check(&w, &parent, NOW - 60)?);
    success(advance(&w)?);
    merge(&w, &other)?;
    let text = success(status(&w, true)?);
    assert_eq!(
        text.matches("[done] deliver:pr-comment [satisfied]")
            .count(),
        2,
        "{text}"
    );
    assert!(text.contains("posted:pr-comment [attested]"), "{text}");
    assert!(text.contains("change#1/implement [current]"), "{text}");
    Ok(())
}
