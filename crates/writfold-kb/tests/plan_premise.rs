//! Premise pins (#257, `docs/rfcs/2026-12-02-premise-pins.md`): a step
//! declares the KB records it relies on (`premise=<ID>`), `plan advance`
//! records the blob ID of each with the done event, and a done step whose
//! premise moved or no longer resolves reads `!stale`, naming the record,
//! while it stays done and the current step stays where it is. A premise
//! that does not resolve refuses the advance and writes nothing. A step
//! with no premise writes the done event it always wrote.
mod support;

use std::path::Path;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const RECORD: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn template(w: &World, name: &str, steps: &[&str]) -> TestResult {
    let steps: Vec<String> = steps.iter().map(|s| format!("  \"{s}\",\n")).collect();
    put(
        &w.kb.join(format!(".writfold/plans/{name}.toml")),
        &format!(
            "schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\n{}]\n",
            steps.concat()
        ),
    )
}

fn plan(w: &World, verb: &str) -> TestResult<(String, u8)> {
    let (run, repo) = (Some(RUN.to_owned()), Some(w.code.clone()));
    let verb = match verb {
        "status" => PlanVerb::Status {
            gates: false,
            run,
            repo,
        },
        "advance" => PlanVerb::Advance { run, repo },
        name => PlanVerb::Set {
            template: Some(name.into()),
            from: None,
            run,
            repo,
        },
    };
    w.run(&w.request(Verb::Plan(verb)))
}

/// The refusal of a verb that must be refused (exit 3), as text.
fn refusal(result: TestResult<(String, u8)>) -> TestResult<String> {
    match result {
        Ok((text, _)) => Err(format!("not refused: {text}").into()),
        Err(e) => Ok(format!("{e:?}")),
    }
}

fn done_file(w: &World, node: &str) -> TestResult<serde_json::Value> {
    let prefix = format!("done-{node}");
    let path = std::fs::read_dir(w.kb.join(format!("runs/{RUN}/plan")))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                (n == format!("{prefix}.json") || n.starts_with(&format!("{prefix}~")))
                    && n.ends_with(".json")
            })
        })
        .ok_or_else(|| format!("{prefix}*.json not found"))?;
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

#[test]
fn a_moved_premise_reads_stale_and_the_step_stays_done() -> TestResult {
    let w = world(&[])?;
    template(&w, "relies", &["decide: premise=HBR-101", "build:"])?;
    let (text, exit) = plan(&w, "relies")?;
    assert_eq!(exit, 0, "{text}");
    let (text, exit) = plan(&w, "advance")?;
    assert_eq!(exit, 0, "{text}");
    let done = done_file(&w, "relies.1~decide")?;
    let blob = git(&w.kb, &["hash-object", RECORD])?;
    assert_eq!(
        done["premises"],
        serde_json::json!([{"record": "HBR-101", "path": RECORD, "blob": blob.trim()}]),
        "{done}"
    );
    let (text, _) = plan(&w, "status")?;
    assert!(text.contains("  premise: HBR-101 [held] @"), "{text}");
    assert!(!text.contains("!stale"), "{text}");

    // The record is edited after the step was done: the step reads stale,
    // naming the record, and stays done; the current step does not move.
    let file = w.kb.join(RECORD);
    let edited = format!("{}\nA later finding.\n", std::fs::read_to_string(&file)?);
    std::fs::write(&file, edited)?;
    let (text, _) = plan(&w, "status")?;
    let row = text
        .lines()
        .find(|l| l.starts_with("step relies#1/decide"))
        .ok_or("a decide row")?;
    assert!(row.contains("[done]") && row.ends_with("!stale"), "{text}");
    assert!(
        text.contains("  why: no longer holds: premise HBR-101 [moved] (done stays done; list the gate or premise again on a later step if it must hold there)"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "  premise: HBR-101 [moved] recorded {}, now ",
            &blob.trim()[..8]
        )),
        "{text}"
    );
    assert!(text.contains("step relies#1/build [current]"), "{text}");
    assert!(text.contains("stale=1"), "{text}");
    // JSON: one `more` entry per premise; resume's plan line is flagged.
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        gates: false,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    request.json = true;
    let json: serde_json::Value = serde_json::from_str(&writfold_kb::run(&request)?.text)?;
    let rows = json["rows"].as_array().ok_or("rows")?;
    let decide = (rows.iter())
        .find(|r| r["id"] == "relies#1/decide")
        .ok_or("a decide row")?;
    let premise = (decide["more"].as_array().ok_or("more")?.iter())
        .find(|m| m["label"] == "premise")
        .ok_or("a premise entry")?;
    assert_eq!(premise["path"], RECORD, "{decide}");
    let (text, _) = w.run(&w.request(Verb::Resume {
        run: Some(RUN.into()),
    }))?;
    let line = (text.lines())
        .find(|l| l.starts_with("plan relies#1/build"))
        .ok_or("a plan line")?;
    assert!(line.contains("!stale"), "{text}");

    // The record is gone: the premise is unresolved, never held.
    std::fs::remove_file(&file)?;
    let (text, _) = plan(&w, "status")?;
    assert!(
        text.contains("premise HBR-101 [unresolved: missing]"),
        "{text}"
    );
    assert!(text.contains("step relies#1/build [current]"), "{text}");
    Ok(())
}

#[test]
fn a_premise_that_does_not_resolve_refuses_the_advance() -> TestResult {
    let w = world(&[])?;
    template(&w, "relies", &["decide: premise=HBR-101 premise=NOPE-1"])?;
    plan(&w, "relies")?;
    let refused = refusal(plan(&w, "advance"))?;
    assert!(
        refused.contains("not advanced: relies#1/decide relies on NOPE-1, which does not resolve here (missing: no record answers this ID); nothing written"),
        "{refused}"
    );
    let written = std::fs::read_dir(w.kb.join(format!("runs/{RUN}/plan")))?
        .flatten()
        .any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("done-relies.1~decide") && n.ends_with(".json"))
        });
    assert!(!written);
    Ok(())
}

#[test]
fn a_premise_is_a_record_id_written_once() -> TestResult {
    let w = world(&[])?;
    template(&w, "twice", &["decide: premise=HBR-101 premise=HBR-101"])?;
    let refused = refusal(plan(&w, "twice"))?;
    assert!(
        refused.contains("step decide names premise HBR-101 twice"),
        "{refused}"
    );
    assert!(refused.contains("line: 4, col: 28, len: 15"), "{refused}");
    template(&w, "bad", &["decide: premise="])?;
    let refused = refusal(plan(&w, "bad"))?;
    assert!(
        refused.contains("premise= does not name a record ID"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn a_step_with_no_premise_writes_the_done_event_it_always_wrote() -> TestResult {
    let w = world(&[])?;
    template(&w, "plain", &["decide:", "build:"])?;
    plan(&w, "plain")?;
    let (text, exit) = plan(&w, "advance")?;
    assert_eq!(exit, 0, "{text}");
    let done = done_file(&w, "plain.1~decide")?;
    let keys: Vec<&String> = done.as_object().ok_or("an object")?.keys().collect();
    assert_eq!(
        keys,
        [
            "digest", "event", "met", "node", "recorded", "records", "run", "saw", "schema"
        ]
    );
    let (text, _) = plan(&w, "status")?;
    assert!(!text.contains("premise"), "{text}");
    Ok(())
}
