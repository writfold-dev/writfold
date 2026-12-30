//! Law P wired (#232): `takes` narrows the issuers whose references can
//! answer a checklist item, and `evidence = "own"` makes every item that
//! names no evidence need evidence made for it. Without either key a
//! checklist reads as before and keeps its digest.
mod checklist;
mod support;

use checklist::{REVIEW, RUN, UNIT, cover, item, put, run_unit, status};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::checklist::Outcome;
use writfold_kb::write::Write;
use writfold_kb::write::observe::Observe;

const PROBE: &str =
    "schema = \"writfold-source/1\"\nkind = \"probe\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\n";

fn set_up(extra: &str) -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    review(&w, extra)?;
    put(&w.kb.join(".writfold/sources/probe.toml"), PROBE)?;
    Ok(w)
}

fn review(w: &World, extra: &str) -> TestResult {
    put(
        &w.kb.join(".writfold/gates/review.toml"),
        &format!("{REVIEW}{extra}"),
    )
}

/// Record an `ok` look, `--for` an item when given; its path.
fn look(w: &World, item: Option<&str>) -> TestResult<String> {
    let o = Observe {
        source: "probe".into(),
        locator: "p99 latency, checkout".into(),
        status: "ok".into(),
        item: item.map(str::to_owned),
        run: Some(RUN.into()),
        ..Observe::default()
    };
    let out = writfold_kb::run(&w.request(Verb::Write(Write::Observe(o))))?;
    let path = (out.text.lines())
        .find_map(|l| l.split("recorded ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .ok_or("no path")?;
    Ok(path.to_owned())
}

fn refusal(result: writfold_kb::error::Result<writfold_kb::emit::Output>) -> String {
    match result {
        Ok(out) => format!("not refused: {}", out.text),
        Err(e) => e.to_string(),
    }
}

#[test]
fn takes_check_refuses_a_look_and_takes_a_receipt() -> TestResult {
    let w = set_up("takes = [\"check\"]\n")?;
    let l = look(&w, None)?;
    let why = refusal(cover(&w, "errors", Outcome::Supported, &[&l]));
    assert!(
        why.contains(
            "review.errors takes evidence issued by a check (takes @.writfold/gates/review.toml:"
        ) && why.contains(&format!("): {l} is a look")),
        "{why}"
    );
    run_unit(&w)?;
    cover(&w, "errors", Outcome::Supported, &["gate:unit"])?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "supported", "{text}");
    Ok(())
}

#[test]
fn adding_takes_makes_a_look_backed_row_stale() -> TestResult {
    let w = set_up("")?;
    let l = look(&w, None)?;
    cover(&w, "errors", Outcome::Supported, &[&l])?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "supported", "{text}");
    review(&w, "takes = [\"check\", \"report\"]\n")?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "stale", "{text}");
    let again = refusal(cover(&w, "errors", Outcome::Supported, &[&l]));
    assert!(
        again.contains("takes evidence issued by a check or a report"),
        "{again}"
    );
    Ok(())
}

#[test]
fn evidence_own_needs_a_look_made_for_the_item() -> TestResult {
    let w = set_up("evidence = \"own\"\nevidence_from = [\"record: unit\"]\n")?;
    let for_errors = look(&w, Some("review.errors"))?;
    let why = refusal(cover(&w, "perf", Outcome::Supported, &[&for_errors]));
    assert!(
        why.contains("review.perf takes its own evidence (a look recorded --for review.perf) (evidence @.writfold/gates/review.toml:"),
        "{why}"
    );
    let unbound = look(&w, None)?;
    assert!(
        refusal(cover(&w, "errors", Outcome::Supported, &[&unbound])).contains("its own evidence")
    );
    cover(&w, "errors", Outcome::Supported, &[&for_errors])?;
    // An item with only evidence_from still refuses a look made for it.
    let for_record = look(&w, Some("review.record"))?;
    let named = refusal(cover(&w, "record", Outcome::Supported, &[&for_record]));
    assert!(named.contains("takes evidence from gate:unit"), "{named}");
    Ok(())
}

#[test]
fn an_item_added_later_needs_its_own_evidence() -> TestResult {
    let w = set_up("evidence = \"own\"\n")?;
    let added = REVIEW.replace(
        "\"perf: no new hot-path allocation\"]",
        "\"perf: no new hot-path allocation\", \"docs: the guide says it\"]",
    );
    put(
        &w.kb.join(".writfold/gates/review.toml"),
        &format!("{added}evidence = \"own\"\n"),
    )?;
    let l = look(&w, Some("review.errors"))?;
    let why = refusal(cover(&w, "docs", Outcome::Supported, &[&l]));
    assert!(why.contains("review.docs takes its own evidence"), "{why}");
    let own = look(&w, Some("review.docs"))?;
    cover(&w, "docs", Outcome::Supported, &[&own])?;
    Ok(())
}

#[test]
fn a_shared_reference_is_counted_in_the_trailer() -> TestResult {
    let w = set_up("")?;
    let l = look(&w, None)?;
    let (text, _) = status(&w)?;
    assert!(!text.contains("shared="), "{text}");
    cover(&w, "errors", Outcome::Supported, &[&l])?;
    cover(&w, "perf", Outcome::Supported, &[&l])?;
    let (text, _) = status(&w)?;
    assert!(text.contains(" shared=1"), "{text}");
    Ok(())
}

#[test]
fn the_keys_are_checked_and_join_the_digest_only_when_written() -> TestResult {
    let w = set_up("")?;
    let lint = |w: &World| -> TestResult<String> {
        let mut request = w.request(Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: false,
            rename: None,
        });
        request.json = true;
        Ok(match writfold_kb::run(&request) {
            Ok(out) => out.text,
            Err(e) => e.to_string(),
        })
    };
    let clean = lint(&w)?;
    assert!(clean.contains("\"errors\":0"), "{clean}");
    for (bad, want) in [
        ("takes = []\n", "names at least one issuer"),
        ("takes = [\"check\", \"check\"]\n", "names check twice"),
        ("takes = [\"receipt\"]\n", "unknown issuer"),
        ("evidence = \"mine\"\n", "not an evidence default"),
    ] {
        review(&w, bad)?;
        let text = lint(&w)?;
        assert!(text.contains(want), "{bad}: {text}");
    }
    review(&w, "none_found = [\"perf\"]\ntakes = [\"check\"]\n")?;
    let text = lint(&w)?;
    assert!(
        text.contains("policy.none-found-untaken")
            && text.contains("takes does not narrow a none-found row"),
        "{text}"
    );
    Ok(())
}
