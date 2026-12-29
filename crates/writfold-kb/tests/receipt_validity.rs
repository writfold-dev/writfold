//! The approved definition selects a clock; the named filing supplies its
//! instant. No sleeps, backdating, or editing writer output (#432, #433).
mod checklist;
mod support;

use checklist::{REVIEW, RUN, UNIT, cover_verb, item, put, rows, standing};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::checklist::Outcome;

const SOURCE: &str = ".writfold/sources/probe.toml";
const DEFINITION: &str = ".writfold/gates/unit.toml";
const EDGE: i64 = NOW + 3600;

fn setup(aged: bool) -> TestResult<World> {
    let w = world(&[])?;
    put(
        &w.kb.join(SOURCE),
        "schema = \"writfold-source/1\"\nkind = \"probe\"\nfreshness = \"ttl\"\ndefault_ttl = \"1h\"\n",
    )?;
    let age = if aged { "ages_as = \"probe\"\n" } else { "" };
    let unit = UNIT.replace("[\"true\"]", "[\"test\", \"!\", \"-f\", \"fail\"]");
    put(&w.code.join(DEFINITION), &format!("{unit}{age}"))?;
    put(
        &w.code.join(".writfold/handoff.toml"),
        "schema = \"writfold-handoff/1\"\nrequired = [\"unit\"]\n",
    )?;
    put(
        &w.kb.join(".writfold/gates/review.toml"),
        &format!("{REVIEW}evidence_from = [\"record: unit\"]\n"),
    )?;
    git(&w.code, &["add", ".writfold"])?;
    git(&w.code, &["commit", "-qm", "approved policy"])?;
    Ok(w)
}

fn file(w: &World, now: i64, pass: bool) -> TestResult<String> {
    let mut req = w.request(Verb::Gate(GateVerb::Run {
        id: "unit".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    }));
    req.now = Some(now);
    let (text, exit) = w.run(&req)?;
    assert_eq!(exit == 0, pass, "{text}");
    assert_eq!(
        standing(&text, "unit"),
        if pass { "satisfied" } else { "failed" },
        "{text}"
    );
    Ok(text
        .split_whitespace()
        .find(|s| s.starts_with("runs/") && s.contains("/gates/") && s.ends_with(".json"))
        .ok_or(text.clone())?
        .to_owned())
}

fn status(w: &World, now: i64) -> TestResult<String> {
    let mut req = w.request(Verb::Gate(GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(now);
    Ok(w.run(&req)?.0)
}

fn handoff(w: &World, now: i64, policy: &str, accept: bool) -> TestResult {
    let mut req = w.request(Verb::Handoff {
        policy: policy.into(),
        candidate: "HEAD".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        base: None,
    });
    req.now = Some(now);
    let (text, exit) = w.run(&req)?;
    assert_eq!(exit, if accept { 0 } else { 2 }, "{text}");
    assert_eq!(text.contains("handoff unit [accepted]"), accept, "{text}");
    assert!(!text.contains("received=yes"), "{text}");
    Ok(())
}

fn cover(w: &World, now: i64, id: &str, reference: &str, accept: bool) -> TestResult {
    let before = rows(&w.kb)?;
    let verb = cover_verb(&w.code, id, Outcome::Supported, &[reference]);
    let mut req = w.request(Verb::Gate(verb));
    req.now = Some(now);
    let result = writfold_kb::run(&req);
    if accept {
        let out = result?;
        assert_eq!(out.exit, 0, "{}", out.text);
    } else {
        match result {
            Ok(out) => return Err(format!("unexpected cover: {}", out.text).into()),
            Err(e) => assert_eq!(e.exit_code(), 3, "{e}"),
        }
        assert_eq!(rows(&w.kb)?, before);
    }
    Ok(())
}

#[test]
fn handoff_uses_the_approved_lifetime_even_when_candidate_drops_it() -> TestResult {
    let w = setup(true)?;
    file(&w, NOW, true)?;
    handoff(&w, NOW, "HEAD", true)?;
    assert_eq!(standing(&status(&w, EDGE)?, "unit"), "satisfied");
    assert_eq!(standing(&status(&w, EDGE + 1)?, "unit"), "stale");
    put(&w.code.join(DEFINITION), UNIT)?;
    git(&w.code, &["commit", "-qam", "remove age from candidate"])?;
    handoff(&w, EDGE, "HEAD^", true)?;
    handoff(&w, EDGE + 1, "HEAD^", false)
}

#[test]
fn a_new_pass_does_not_renew_a_named_path_on_write() -> TestResult {
    let w = setup(true)?;
    let first = file(&w, NOW, true)?;
    cover(&w, EDGE + 1, "errors", &first, false)?;
    let second = file(&w, EDGE + 1, true)?;
    assert_ne!(first, second);
    cover(&w, EDGE + 1, "record", "gate:unit", true)?;
    cover(&w, EDGE + 1, "perf", &second, true)?;
    cover(&w, EDGE + 1, "errors", &first, false)
}

#[test]
fn reread_checks_the_cited_time_not_the_winner_or_its_position() -> TestResult {
    let w = setup(true)?;
    let first = file(&w, NOW, true)?;
    file(&w, EDGE, true)?;
    cover(&w, EDGE, "errors", &first, true)?;
    let cover_text = rows(&w.kb)?
        .into_iter()
        .map(|p| std::fs::read_to_string(p).unwrap_or_default())
        .find(|t| t.contains("\"errors\""))
        .ok_or("cover row for errors")?;
    assert!(
        cover_text.contains("\"standing\": \"satisfied\""),
        "fresh cited receipt must record standing=satisfied:\n{cover_text}"
    );
    cover(&w, EDGE, "record", "gate:unit", true)?;
    assert_eq!(item(&status(&w, EDGE)?, "errors"), "supported");
    let text = status(&w, EDGE + 1)?;
    assert_eq!(standing(&text, "unit"), "satisfied", "{text}");
    assert_eq!(item(&text, "record"), "supported", "{text}");
    assert_eq!(item(&text, "errors"), "stale", "{text}");
    Ok(())
}

#[test]
fn a_new_failure_blocks_a_live_pass_and_is_not_evidence_after_recovery() -> TestResult {
    let w = setup(true)?;
    let first = file(&w, NOW, true)?;
    put(&w.code.join("fail"), "")?;
    let failed = file(&w, NOW + 1, false)?;
    cover(&w, NOW + 1, "errors", &first, false)?;
    std::fs::remove_file(w.code.join("fail"))?;
    file(&w, NOW + 2, true)?;
    cover(&w, NOW + 2, "errors", &first, true)?;
    cover(&w, NOW + 2, "perf", &failed, false)
}

#[test]
fn unreadable_catalog_is_not_an_undeclared_kind() -> TestResult {
    for aged in [false, true] {
        let w = setup(aged)?;
        let path = file(&w, NOW, true)?;
        std::fs::remove_file(w.kb.join(SOURCE))?;
        handoff(&w, EDGE + 1, "HEAD", true)?;
        put(&w.kb.join(SOURCE), "not toml")?;
        handoff(&w, EDGE + 1, "HEAD", !aged)?;
        cover(&w, EDGE + 1, "errors", &path, !aged)?;
    }
    Ok(())
}
