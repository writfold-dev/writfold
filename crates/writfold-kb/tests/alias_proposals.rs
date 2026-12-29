//! #22: `propose alias TARGET --phrase P`, a lookup miss the caller
//! reports, reproduced through the real `find` and queued locally only;
//! `proposals accept` rechecks it and adds the phrase to the target's
//! `aliases`. Over the invented fixture KB.
mod support;

use serde_json::Value;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::proposal::{self, ProposalVerb, ProposeAlias};
use writfold_kb::verbs::find::Filter;

const RUNBOOK: &str = "runbook:ops/restart-harbor";
const RUNBOOK_FILE: &str = "runbooks/ops/restart-harbor.md";

fn alias(target: &str, phrase: &str) -> Verb {
    Verb::Proposal(ProposalVerb::Alias(Box::new(ProposeAlias {
        target: target.into(),
        phrase: phrase.into(),
        session: Some("s1".into()),
    })))
}

/// The JSON answer and exit code of a verb, or the refusal's exit code.
fn json(w: &World, verb: Verb) -> TestResult<(Value, u8)> {
    let mut request = w.request(verb);
    request.json = true;
    match writfold_kb::run(&request) {
        Ok(output) => Ok((serde_json::from_str(&output.text)?, output.exit)),
        Err(error) => Ok((Value::Null, error.exit_code())),
    }
}

fn ids(w: &World) -> Vec<String> {
    proposal::all(&w.kb.join(".git/writfold"))
        .into_iter()
        .map(|p| p.id)
        .collect()
}

fn find_ids(w: &World, text: &str) -> TestResult<Vec<String>> {
    let (body, _) = json(
        w,
        Verb::Find {
            text: text.into(),
            filter: Filter::default(),
            signatures: false,
        },
    )?;
    let rows = body["rows"].as_array().ok_or("rows")?;
    Ok(rows
        .iter()
        .filter(|r| r["matched_on"] != "suggestion")
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect())
}

fn accept(w: &World, id: &str) -> TestResult<(Value, u8)> {
    let mut request = w.operator_request(Verb::Proposal(ProposalVerb::Accept { id: id.into() }));
    request.json = true;
    match writfold_kb::run(&request) {
        Ok(output) => Ok((serde_json::from_str(&output.text)?, output.exit)),
        Err(error) => Ok((Value::Null, error.exit_code())),
    }
}

fn more(row: &Value, label: &str) -> String {
    (row["more"].as_array().into_iter().flatten())
        .find(|m| m["label"] == label)
        .and_then(|m| m["text"].as_str())
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn a_reported_miss_is_queued_locally_and_accepted_into_aliases() -> TestResult {
    let w = world(&[])?;
    // The marker would make other proposals tracked; never this kind.
    std::fs::create_dir_all(w.kb.join(".writfold/proposals"))?;
    std::fs::write(w.kb.join(".writfold/proposals/.tracked"), "")?;
    let (body, exit) = json(&w, alias(RUNBOOK, "zebra bounce"))?;
    assert_eq!(exit, 0, "{body}");
    assert_eq!(body["trailer"]["offer"], "offer");
    let row = &body["rows"][0];
    assert_eq!(row["kind"], "proposal");
    assert!(
        row["flags"]
            .as_array()
            .ok_or("flags")?
            .contains(&"local".into())
    );
    let eval: Value = serde_json::from_str(&more(row, "eval"))?;
    assert_eq!(eval["query"], "zebra bounce");
    assert_eq!(eval["expect"][0], RUNBOOK);
    let queued = ids(&w);
    assert_eq!(queued.len(), 1);
    // The phrase is in no file of the work tree before acceptance.
    let tracked = git(&w.kb, &["status", "--porcelain", "--untracked-files=all"])?;
    assert!(
        tracked.contains(".tracked") && !tracked.contains(".json"),
        "{tracked}"
    );
    // Reporting the same pair again leaves one proposal.
    let (_, again) = json(&w, alias(RUNBOOK, "zebra bounce"))?;
    assert_eq!((again, ids(&w)), (0, queued.clone()));
    // So does another session reporting it: the ID is the pair's.
    let other = Verb::Proposal(ProposalVerb::Alias(Box::new(ProposeAlias {
        target: RUNBOOK.into(),
        phrase: "zebra bounce".into(),
        session: Some("s2".into()),
    })));
    assert_eq!((json(&w, other)?.1, ids(&w)), (0, queued.clone()));

    let (body, exit) = accept(&w, &queued[0])?;
    assert_eq!(exit, 0, "{body}");
    assert_eq!(body["trailer"]["accept"], "applied");
    let text = std::fs::read_to_string(w.kb.join(RUNBOOK_FILE))?;
    assert!(text.contains("aliases: [zebra bounce]\n"), "{text}");
    assert!(
        text.contains("alerts: [harbor-5xx]\nassets: [harbor-api]\n"),
        "{text}"
    );
    assert!(ids(&w).is_empty());
    assert_eq!(
        find_ids(&w, "zebra bounce")?.first().map(String::as_str),
        Some(RUNBOOK)
    );
    Ok(())
}

#[test]
fn a_retry_after_the_write_clears_the_queue_without_a_second_alias() -> TestResult {
    let w = world(&[])?;
    json(&w, alias(RUNBOOK, "zebra bounce"))?;
    let id = ids(&w).pop().ok_or("queued")?;
    let file =
        w.kb.join(".git/writfold/proposals")
            .join(format!("{id}.json"));
    let kept = std::fs::read(&file)?;
    accept(&w, &id)?;
    // A crash between the write and the queue's removal.
    std::fs::write(&file, kept)?;
    let (body, exit) = accept(&w, &id)?;
    assert_eq!(exit, 0, "{body}");
    assert_eq!(body["trailer"]["accept"], "already-applied");
    let text = std::fs::read_to_string(w.kb.join(RUNBOOK_FILE))?;
    assert_eq!(text.matches("zebra bounce").count(), 1, "{text}");
    assert!(ids(&w).is_empty());
    Ok(())
}

#[test]
fn a_changed_target_or_a_new_owner_refuses_and_keeps_everything() -> TestResult {
    let w = world(&[])?;
    json(&w, alias(RUNBOOK, "zebra bounce"))?;
    let id = ids(&w).pop().ok_or("queued")?;
    let path = w.kb.join(RUNBOOK_FILE);
    let changed = std::fs::read_to_string(&path)? + "\nAlso page the owner.\n";
    std::fs::write(&path, &changed)?;
    assert_eq!(accept(&w, &id)?.1, 3);
    assert_eq!(std::fs::read_to_string(&path)?, changed);
    assert_eq!(ids(&w), std::slice::from_ref(&id));

    let w = world(&[])?;
    json(&w, alias(RUNBOOK, "zebra bounce"))?;
    let id = ids(&w).pop().ok_or("queued")?;
    let other = w.kb.join("signatures/fsync-stall.md");
    let text =
        std::fs::read_to_string(&other)?.replacen("---\n", "---\naliases: [zebra bounce]\n", 1);
    std::fs::write(&other, text)?;
    git(&w.kb, &["commit", "-q", "-am", "another owner"])?;
    let before = std::fs::read_to_string(&path)?;
    assert_eq!(accept(&w, &id)?.1, 3);
    assert_eq!(std::fs::read_to_string(&path)?, before);
    assert_eq!(ids(&w), [id]);
    Ok(())
}

#[test]
fn pairs_that_are_not_misses_queue_nothing_and_exit_2() -> TestResult {
    let w = world(&[])?;
    // A phrase that already names a record exactly.
    let (body, exit) = json(&w, alias(RUNBOOK, "HBR-101"))?;
    assert_eq!(
        (exit, &body["trailer"]["offer"]),
        (2, &"named".into()),
        "{body}"
    );
    // The target is the first row already.
    let (body, exit) = json(&w, alias(RUNBOOK, "Restart the Harbor API"))?;
    assert_eq!(
        (exit, &body["trailer"]["offer"]),
        (2, &"found".into()),
        "{body}"
    );
    assert!(!more(&body["rows"][0], "eval").is_empty());
    // A JSON record has no aliases front matter.
    let (body, exit) = json(&w, alias("harbor-db", "the ledger box"))?;
    assert_eq!(
        (exit, &body["trailer"]["offer"]),
        (2, &"ineligible".into()),
        "{body}"
    );
    assert!(ids(&w).is_empty());
    // An unknown target is refused.
    assert_eq!(json(&w, alias("no-such-record", "anything"))?.1, 3);
    assert!(ids(&w).is_empty());
    Ok(())
}

#[test]
fn rank_five_is_found_and_rank_six_is_a_miss() -> TestResult {
    let w = world(&[])?;
    for n in 1..=7 {
        let file = w.kb.join(format!("signatures/quill-{n}.md"));
        let body = format!("---\ntitle: Signal {n}\n---\n\nThe quillfeather gauge {n}.\n");
        std::fs::write(file, body)?;
    }
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "seven"])?;
    let rows = find_ids(&w, "quillfeather")?;
    assert!(rows.len() >= 6, "{rows:?}");
    let (body, exit) = json(&w, alias(&rows[4], "quillfeather"))?;
    assert_eq!(
        (exit, &body["trailer"]["offer"]),
        (2, &"found".into()),
        "{body}"
    );
    let (body, exit) = json(&w, alias(&rows[5], "quillfeather"))?;
    assert_eq!(
        (exit, &body["trailer"]["offer"]),
        (0, &"offer".into()),
        "{body}"
    );
    assert_eq!(more(&body["rows"][0], "first"), rows[..5].join(", "));
    Ok(())
}

#[test]
fn show_names_the_pair_its_first_rows_pin_and_eval_row() -> TestResult {
    let w = world(&[])?;
    json(&w, alias(RUNBOOK, "zebra bounce"))?;
    let id = ids(&w).pop().ok_or("queued")?;
    let (body, exit) = json(&w, Verb::Proposal(ProposalVerb::Show { id }))?;
    assert_eq!(exit, 0);
    let row = &body["rows"][0];
    assert_eq!(row["text"], format!("alias \"zebra bounce\" for {RUNBOOK}"));
    assert_eq!(more(row, "phrase"), "zebra bounce");
    assert!(!more(row, "pin").is_empty() && !more(row, "eval").is_empty());
    assert!(more(row, "call").is_empty());
    Ok(())
}
