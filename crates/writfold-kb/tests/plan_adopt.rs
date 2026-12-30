//! Premise adoption (#327, `docs/rfcs/2026-12-02-premise-pins.md`,
//! "Adoption: implementation amendment"): `plan repin --step --premise
//! --revision` adopts, on the record, the present revision of one premise
//! of one done step. The done event keeps its bytes, the adoption is a file
//! beside it, a status read never adopts, the premise line says it stands
//! on an adoption, and every target that is missing, ambiguous, unresolved
//! or not the one named is refused with nothing written.
mod support;

use std::path::Path;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::plan::{PlanVerb, Selection};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const RECORD: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";

fn template(w: &World, name: &str, steps: &[&str]) -> TestResult {
    let steps: Vec<String> = steps.iter().map(|s| format!("  \"{s}\",\n")).collect();
    let path = w.kb.join(format!(".writfold/plans/{name}.toml"));
    std::fs::create_dir_all(path.parent().ok_or("a parent")?)?;
    std::fs::write(
        path,
        format!(
            "schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\n{}]\n",
            steps.concat()
        ),
    )?;
    Ok(())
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

fn adopt(w: &World, step: &str, premise: &str, revision: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Plan(PlanVerb::Repin {
        reason: "the edit keeps the finding the step relied on".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        premise: Some(Selection {
            step: step.into(),
            premise: premise.into(),
            revision: revision.into(),
        }),
    })))
}

fn refusal(result: TestResult<(String, u8)>) -> TestResult<String> {
    match result {
        Ok((text, _)) => Err(format!("not refused: {text}").into()),
        Err(e) => Ok(format!("{e:?}")),
    }
}

fn blob(w: &World, path: &str) -> TestResult<String> {
    Ok(git(&w.kb, &["hash-object", path])?.trim().to_owned())
}

fn edit(w: &World, line: &str) -> TestResult {
    let file = w.kb.join(RECORD);
    let text = format!("{}\n{line}\n", std::fs::read_to_string(&file)?);
    std::fs::write(&file, text)?;
    Ok(())
}

fn adoptions(kb: &Path) -> Vec<String> {
    let dir = kb.join(format!("runs/{RUN}/plan/adoptions"));
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A done step relying on HBR-101, then the record edited.
fn moved(w: &World) -> TestResult<(String, String)> {
    template(w, "relies", &["decide: premise=HBR-101", "build:"])?;
    assert_eq!(plan(w, "relies")?.1, 0);
    assert_eq!(plan(w, "advance")?.1, 0);
    let recorded = blob(w, RECORD)?;
    edit(w, "A later finding.")?;
    Ok((recorded, blob(w, RECORD)?))
}

#[test]
fn an_adoption_is_a_file_beside_the_done_event_and_says_so() -> TestResult {
    let w = world(&[])?;
    let (recorded, now) = moved(&w)?;
    let done = std::fs::read_dir(w.kb.join(format!("runs/{RUN}/plan")))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| n.starts_with("done-relies.1~decide") && n.ends_with(".json"))
        .map(|n| format!("runs/{RUN}/plan/{n}"))
        .ok_or("done-relies.1~decide*.json not found")?;
    let before = blob(&w, &done)?;
    // Status reads never adopt: twice, and nothing is written.
    for _ in 0..2 {
        let (text, _) = plan(&w, "status")?;
        assert!(text.contains("premise: HBR-101 [moved]"), "{text}");
    }
    assert!(adoptions(&w.kb).is_empty());
    let (text, exit) = adopt(&w, "relies#1/decide", "HBR-101", &now[..8])?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("a statement on the record, not a check"),
        "{text}"
    );
    assert_eq!(blob(&w, &done)?, before, "the done event keeps its bytes");
    let names = adoptions(&w.kb);
    assert_eq!(names, ["adopt-relies.1~decide@HBR-101.1.json"]);
    let file = format!("runs/{RUN}/plan/adoptions/{}", names[0]);
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(w.kb.join(&file))?)?;
    assert_eq!(value["schema"], "writfold-plan-adoption/1");
    assert_eq!(value["from"], recorded.as_str());
    assert_eq!(value["to"]["blob"], now.as_str());
    assert_eq!(value["done"]["path"], done.as_str());
    let (text, _) = plan(&w, "status")?;
    let row = (text.lines())
        .find(|l| l.starts_with("step relies#1/decide"))
        .ok_or("a decide row")?;
    assert!(row.contains("[done]") && !row.contains("!stale"), "{text}");
    assert!(
        row.contains(&done),
        "the done event stays the record: {text}"
    );
    assert!(
        text.contains(&format!(
            "  premise: HBR-101 [adopted] recorded {}, adopted {} by owner: the edit keeps the finding the step relied on @{file}:1",
            &recorded[..8],
            &now[..8]
        )),
        "{text}"
    );
    assert!(text.contains("step relies#1/build [current]"), "{text}");
    // The record moves again: the adoption no longer holds.
    edit(&w, "Another finding.")?;
    let again = blob(&w, RECORD)?;
    let (text, _) = plan(&w, "status")?;
    assert!(
        text.contains(&format!(
            "premise: HBR-101 [adopted, moved] recorded {}, adopted {}, now {} by owner",
            &recorded[..8],
            &now[..8],
            &again[..8]
        )),
        "{text}"
    );
    assert!(text.contains("premise HBR-101 [adopted, moved]"), "{text}");
    // A second adoption takes the next ordinal and is the one in force.
    let (text, exit) = adopt(&w, "relies#1/decide", "HBR-101", &again)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(adoptions(&w.kb).len(), 2);
    let (text, _) = plan(&w, "status")?;
    assert!(text.contains("[adopted] recorded"), "{text}");
    assert!(
        text.contains(&format!("adopted {} by", &again[..8])),
        "{text}"
    );
    assert_eq!(blob(&w, &done)?, before);
    Ok(())
}

#[test]
fn every_target_that_is_not_the_one_named_is_refused() -> TestResult {
    let w = world(&[])?;
    let (recorded, now) = moved(&w)?;
    let cases = [
        (
            "relies#1/nope",
            "HBR-101",
            &now[..8],
            "relies#1/nope is not a step of run",
        ),
        (
            "relies#1/build",
            "HBR-101",
            &now[..8],
            "relies#1/build is not done",
        ),
        (
            "relies#1/decide",
            "HBR-999",
            &now[..8],
            "recorded no premise HBR-999 (it recorded: HBR-101)",
        ),
        (
            "relies#1/decide",
            "HBR-101",
            &recorded[..8],
            "review the record as it is now and name that revision",
        ),
    ];
    for (step, id, revision, why) in cases {
        let refused = refusal(adopt(&w, step, id, revision))?;
        assert!(
            refused.contains(why) && refused.contains("nothing written"),
            "{refused}"
        );
    }
    let refused = refusal(adopt(&w, "relies#1/decide", "HBR-101", "0123"))?;
    assert!(refused.contains("eight or more hex digits"), "{refused}");
    assert!(adoptions(&w.kb).is_empty());
    // Back at the recorded bytes: nothing moved, nothing to adopt.
    git(&w.kb, &["checkout", "--", RECORD])?;
    let refused = refusal(adopt(&w, "relies#1/decide", "HBR-101", &recorded))?;
    assert!(refused.contains("nothing to adopt"), "{refused}");
    // The record gone: unresolved, refused.
    std::fs::remove_file(w.kb.join(RECORD))?;
    let refused = refusal(adopt(&w, "relies#1/decide", "HBR-101", &now[..8]))?;
    assert!(
        refused.contains("HBR-101 does not resolve here (missing"),
        "{refused}"
    );
    assert!(adoptions(&w.kb).is_empty());
    Ok(())
}

#[test]
fn an_adoption_changes_its_own_step_only() -> TestResult {
    let w = world(&[])?;
    template(
        &w,
        "twice",
        &[
            "decide: premise=HBR-101",
            "review: premise=HBR-101",
            "build:",
        ],
    )?;
    plan(&w, "twice")?;
    plan(&w, "advance")?;
    plan(&w, "advance")?;
    edit(&w, "A later finding.")?;
    let now = blob(&w, RECORD)?;
    // Written; the answer still exits 2, since the other step is stale.
    let (text, exit) = adopt(&w, "twice#1/decide", "HBR-101", &now[..8])?;
    assert!(exit == 2 && text.contains("# note: recorded"), "{text}");
    let (text, _) = plan(&w, "status")?;
    let row = |id: &str| {
        (text.lines())
            .find(|l| l.starts_with(id))
            .unwrap_or_default()
    };
    assert!(!row("step twice#1/decide").contains("!stale"), "{text}");
    assert!(row("step twice#1/review").contains("!stale"), "{text}");
    assert!(text.contains("premise: HBR-101 [moved]"), "{text}");
    assert!(text.contains("step twice#1/build [current]"), "{text}");
    Ok(())
}

#[test]
fn the_policy_repin_is_unchanged_and_takes_no_premise() -> TestResult {
    let w = world(&[])?;
    moved(&w)?;
    let refused = refusal(w.run(&w.request(Verb::Plan(PlanVerb::Repin {
        reason: "x".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        premise: None,
    }))))?;
    assert!(refused.contains("not repinned"), "{refused}");
    assert!(adoptions(&w.kb).is_empty());
    Ok(())
}
