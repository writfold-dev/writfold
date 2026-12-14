//! The `next:` line of a checklist's first owed item (#234): every
//! proposed reference answers the item alone (law P), so the cover command
//! printed, run as printed, covers it; a reference merely present in the
//! run is never proposed; without one, the line names the command that
//! makes what answers it. Every `next:` line in the goldens uses only the
//! closed list of placeholders.
mod checklist;
mod support;

use checklist::{REVIEW, RUN, UNIT, gate, put, run_unit, status};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::checklist::Outcome;
use writfold_kb::gate::checklist::propose::closed;
use writfold_kb::write::Write;
use writfold_kb::write::observe::Observe;

const PROBE: &str =
    "schema = \"writfold-source/1\"\nkind = \"probe\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\n";

fn set_up(extra: &str) -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    put(
        &w.kb.join(".writfold/gates/review.toml"),
        &format!("{REVIEW}{extra}"),
    )?;
    put(&w.kb.join(".writfold/sources/probe.toml"), PROBE)?;
    Ok(w)
}

fn look(w: &World, item: Option<&str>) -> TestResult<String> {
    let o = Observe {
        source: "probe".into(),
        locator: "p99 latency".into(),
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

/// The first checklist `next:` line of `gate status`.
fn next(w: &World) -> TestResult<String> {
    let (text, _) = status(w)?;
    let line = (text.lines())
        .skip_while(|l| !l.starts_with("gate review "))
        .find_map(|l| l.trim().strip_prefix("next: writfold kb "))
        .ok_or_else(|| format!("no next line: {text}"))?;
    assert!(closed(line), "{line}");
    Ok(line.to_owned())
}

/// Run a printed `gate cover` command, `WHO` as `agent`.
fn run_cover(w: &World, line: &str) -> TestResult<(String, u8)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let [
        "gate",
        "cover",
        g,
        item,
        "supported",
        rest @ ..,
        "--by",
        "WHO",
        "--run",
        run,
    ] = words.as_slice()
    else {
        return Err(format!("not a cover command: {line}").into());
    };
    let refs: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();
    gate(
        w,
        GateVerb::Cover(writfold_kb::gate::checklist::Cover {
            gate: (*g).into(),
            item: (*item).into(),
            outcome: Outcome::Supported,
            references: refs,
            reason: None,
            note: None,
            by: "agent".into(),
            run: Some((*run).into()),
            repo: Some(w.code.clone()),
        }),
    )
}

#[test]
fn a_reference_present_in_the_run_is_not_proposed_until_it_answers() -> TestResult {
    let w = set_up("own_evidence = [\"errors\"]\n")?;
    let unbound = look(&w, None)?;
    let line = next(&w)?;
    assert!(
        !line.contains(&unbound),
        "an unbound look was proposed: {line}"
    );
    assert!(
        line.starts_with(&format!("observe --source KIND --locator TEXT --status ok --for review.errors --run {RUN}, then: writfold kb gate cover review errors supported FILE --by WHO --run {RUN}")),
        "{line}"
    );
    // Run as printed: the look it makes is then proposed, and covers.
    let made = look(&w, Some("review.errors"))?;
    let line = next(&w)?;
    assert_eq!(
        line,
        format!("gate cover review errors supported {made} --by WHO --run {RUN}")
    );
    let (text, exit) = run_cover(&w, &line)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_met_gate_is_proposed_and_covers() -> TestResult {
    let w = set_up("")?;
    run_unit(&w)?;
    let line = next(&w)?;
    assert_eq!(
        line,
        format!("gate cover review errors supported gate:unit --by WHO --run {RUN}"),
        "{line}"
    );
    let (text, exit) = run_cover(&w, &line)?;
    assert_eq!(exit, 0, "{text}");
    let (text, _) = status(&w)?;
    assert!(text.contains("item: errors [supported]"), "{text}");
    Ok(())
}

#[test]
fn a_named_gate_not_met_is_named() -> TestResult {
    let w = set_up("evidence_from = [\"errors: unit\"]\n")?;
    let line = next(&w)?;
    assert_eq!(line, format!("gate run unit --run {RUN}"), "{line}");
    run_unit(&w)?;
    let line = next(&w)?;
    assert_eq!(
        line,
        format!("gate cover review errors supported gate:unit --by WHO --run {RUN}")
    );
    Ok(())
}

#[test]
fn an_agent_profile_is_prepared_for_the_item() -> TestResult {
    let w = set_up("evidence_from = [\"errors: agent:reviewer\"]\n")?;
    let line = next(&w)?;
    assert_eq!(
        line,
        format!("agent prepare reviewer --input FILE --out DIR --for review.errors --run {RUN}")
    );
    Ok(())
}

#[test]
fn every_golden_next_line_uses_the_closed_placeholders() -> TestResult {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let text = std::fs::read_to_string(entry?.path())?;
        for line in text.lines() {
            if let Some(next) = line.trim().strip_prefix("next: ")
                && next.starts_with("writfold kb gate cover")
                && !closed(next)
            {
                bad.push(next.to_owned());
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
    assert!(!closed(
        "writfold kb gate cover review errors supported REF… --by WHO"
    ));
    Ok(())
}
