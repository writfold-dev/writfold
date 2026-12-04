//! Record revisions and replacement (#256,
//! `docs/rfcs/2026-12-03-record-revisions.md`): a record citation may pin
//! the revision it read (`blob=`), `stale` then says whether the record
//! moved since, and the readers keep state and currency apart, give the
//! route to the cited text and name a replaced record's successor, or say
//! why none can be told.
mod support;

use std::path::Path;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;

const OLD: &str = "proposals/decision/2026-01-10-single-writer.md";
const LIVE: &str = "proposals/decision/2026-03-02-batch-ledger-writes/proposal.md";
const DRAFT: &str = "proposals/decision/2026-04-01-shard-ledger/proposal.md";
const LIVE_ID: &str = "decision/2026-03-02-batch-ledger-writes";
const DRAFT_ID: &str = "decision/2026-04-01-shard-ledger";
const NOTE: &str = "harbor/STATUS.md";

fn edit(w: &World, path: &str, from: &str, to: &str) -> TestResult {
    let file = w.kb.join(path);
    let text = std::fs::read_to_string(&file)?;
    assert!(text.contains(from), "{path} holds no {from:?}");
    std::fs::write(&file, text.replacen(from, to, 1))?;
    Ok(())
}

fn append(w: &World, path: &str, text: &str) -> TestResult {
    let file = w.kb.join(path);
    let mut body = std::fs::read_to_string(&file)?;
    body.push_str(text);
    std::fs::write(&file, body)?;
    Ok(())
}

fn commit(kb: &Path, message: &str) -> TestResult<String> {
    git(kb, &["add", "-A"])?;
    git(kb, &["commit", "-q", "-m", message])?;
    git(kb, &["rev-parse", "HEAD"])
}

fn stale(w: &World, json: bool) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Stale {
        scope: None,
        offline: false,
        cached: false,
    });
    request.json = json;
    w.run(&request)
}

fn status(w: &World, target: &str) -> TestResult<String> {
    Ok(w.run(&w.request(Verb::Status {
        target: target.into(),
    }))?
    .0)
}

/// The JSON rows of an answer.
fn rows(text: &str) -> TestResult<Vec<serde_json::Value>> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    Ok(value["rows"].as_array().cloned().unwrap_or_default())
}

/// The `more` entries labelled `label` of every row.
fn more(rows: &[serde_json::Value], label: &str) -> Vec<serde_json::Value> {
    (rows.iter())
        .flat_map(|r| r["more"].as_array().cloned().unwrap_or_default())
        .filter(|m| m["label"] == label)
        .collect()
}

/// The draft becomes `proposed` and the accepted decision cites it at the
/// revision it has now; the project's status then cites the accepted
/// decision at its revision. Returns the accepted decision's blob and the
/// commit that holds both citations.
fn pinned_pair(w: &World) -> TestResult<(String, String)> {
    edit(w, DRAFT, "status: draft", "status: proposed")?;
    let draft = git(&w.kb, &["hash-object", DRAFT])?;
    append(
        w,
        LIVE,
        &format!(
            "\nSharding was weighed ⟦cite kind=proposal id={DRAFT_ID} state=proposed blob={draft}⟧.\n"
        ),
    )?;
    let live = git(&w.kb, &["hash-object", LIVE])?;
    append(
        w,
        NOTE,
        &format!(
            "\nWrites are batched ⟦cite kind=proposal id={LIVE_ID} state=accepted blob={live}⟧.\n"
        ),
    )?;
    let at = commit(&w.kb, "cite")?;
    Ok((live, at))
}

/// The `stale` row lines about `id`, with their continuation lines.
fn about(text: &str, id: &str) -> String {
    let head = format!("cite proposal:{id} ");
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        if !line.starts_with("  ") {
            inside = line.starts_with(&head);
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn a_pinned_record_reads_moved_with_its_state_apart() -> TestResult {
    let w = world(&[])?;
    let (live, at) = pinned_pair(&w)?;
    let (text, _) = stale(&w, false)?;
    assert_eq!(about(&text, LIVE_ID), "", "{text}");
    assert_eq!(about(&text, DRAFT_ID), "", "{text}");
    // The accepted decision's text moves; its state does not.
    edit(&w, LIVE, "Group ledger writes", "Group the ledger's writes")?;
    let (all, _) = stale(&w, false)?;
    let text = about(&all, LIVE_ID);
    let shown = &live[..8];
    assert!(text.contains("[changed]"), "{all}");
    assert!(text.contains(&format!("revision {shown} → ")), "{text}");
    assert!(
        text.contains(&format!(
            "record: proposal/{LIVE_ID} [accepted] @{LIVE}:5 !stale"
        )),
        "{text}"
    );
    // The cited text is in the commit that cited it: the route is `--at`.
    let at12 = &at[..12];
    assert!(
        text.contains(&format!(
            "old: {shown} at {at12}: writfold kb status proposal/{LIVE_ID} --at {at12}"
        )),
        "{text}"
    );
    // That route reads the record as it was cited.
    let (then, exit) = w.run(&w.request(Verb::At {
        commit: at12.to_owned(),
        verb: Box::new(Verb::Status {
            target: format!("proposal/{LIVE_ID}"),
        }),
    }))?;
    assert_eq!(exit, 0, "{then}");
    assert!(then.contains("[accepted] Batch ledger writes"), "{then}");
    assert!(then.contains("index=at"), "{then}");
    // JSON: state and currency are two fields.
    let (json, _) = stale(&w, true)?;
    let records = more(&rows(&json)?, "record");
    assert_eq!(records.len(), 1, "{json}");
    assert_eq!(records[0]["text"], format!("proposal/{LIVE_ID} [accepted]"));
    assert_eq!(records[0]["status"], "accepted");
    assert_eq!(records[0]["current"], "no");
    // `why` shows the proposed record cited by the accepted one as fresh.
    let mut request = w.request(Verb::Why {
        text: "Batch ledger writes".into(),
        sections: Vec::new(),
    });
    request.json = true;
    let (json, _) = w.run(&request)?;
    let records = more(&rows(&json)?, "record");
    let proposed: Vec<_> = (records.iter())
        .filter(|m| m["status"] == "proposed")
        .collect();
    assert_eq!(proposed.len(), 1, "{json}");
    assert_eq!(proposed[0]["current"], "yes");
    Ok(())
}

#[test]
fn a_revision_not_in_the_clone_is_unresolved_never_the_successor() -> TestResult {
    let w = world(&[])?;
    let missing = "f".repeat(40);
    append(
        &w,
        DRAFT,
        &format!("\nIt replaces ⟦cite kind=record path={OLD} state=superseded blob={missing}⟧.\n"),
    )?;
    commit(&w.kb, "cite an absent revision")?;
    let (text, _) = stale(&w, false)?;
    assert!(text.contains("[changed]"), "{text}");
    let old = (text.lines())
        .find(|l| l.trim_start().starts_with("old:"))
        .ok_or("no old: line")?;
    assert!(old.contains("ffffffff [unresolved]"), "{old}");
    assert!(!old.contains(LIVE_ID), "the successor was offered: {old}");
    assert!(
        text.contains(&format!("successor: proposal/{LIVE_ID} [accepted]")),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_unpinned_record_citation_reads_as_before() -> TestResult {
    let w = world(&[])?;
    append(
        &w,
        DRAFT,
        &format!("\nIt builds on ⟦cite kind=proposal id={LIVE_ID} state=accepted⟧.\n"),
    )?;
    commit(&w.kb, "cite unpinned")?;
    edit(&w, LIVE, "Group ledger writes", "Group the ledger's writes")?;
    let (text, _) = stale(&w, false)?;
    assert_eq!(about(&text, LIVE_ID), "", "{text}");
    assert!(!text.contains("\n  record:"), "{text}");
    Ok(())
}

#[test]
fn a_chain_with_a_gap_a_cycle_or_a_branch_tells_no_successor() -> TestResult {
    let told = world(&[])?;
    let text = status(&told, &format!("proposal/{LIVE_ID}"))?;
    assert!(!text.contains("successor"), "{text}");
    let text = status(&told, "decision/2026-01-10-single-writer")?;
    assert!(
        text.contains(&format!(
            "via: live successor proposal/{LIVE_ID} [accepted]"
        )),
        "{text}"
    );
    // A gap: the successor named is no record.
    let gap = world(&[])?;
    edit(&gap, OLD, LIVE_ID, "decision/2026-05-01-nowhere")?;
    let text = status(&gap, "decision/2026-01-10-single-writer")?;
    assert!(text.contains("via: successor unknown: "), "{text}");
    assert!(text.contains("which no record answers"), "{text}");
    assert!(text.contains("!successor-unknown"), "{text}");
    let (text, exit) = gap.run(&gap.request(Verb::Why {
        text: "One writer process".into(),
        sections: Vec::new(),
    }))?;
    assert!(text.contains("!successor-unknown"), "{text}");
    assert_eq!(exit, 2, "{text}");
    // A cycle: the successor names the first record again.
    let cycle = world(&[])?;
    edit(&cycle, LIVE, "status: accepted", "status: superseded")?;
    edit(
        &cycle,
        LIVE,
        "superseded_by:\n",
        "superseded_by: decision/2026-01-10-single-writer\n",
    )?;
    let text = status(&cycle, "decision/2026-01-10-single-writer")?;
    assert!(text.contains("already on the chain"), "{text}");
    assert!(!text.contains("live successor"), "{text}");
    // A branch: two files claim the successor's ID.
    let branch = world(&[])?;
    let copy = branch
        .kb
        .join("proposals/decision/2026-03-03-copy/proposal.md");
    std::fs::create_dir_all(copy.parent().ok_or("no parent")?)?;
    std::fs::copy(branch.kb.join(LIVE), &copy)?;
    let text = status(&branch, "decision/2026-01-10-single-writer")?;
    assert!(text.contains("2 files claim"), "{text}");
    assert!(!text.contains("live successor"), "{text}");
    Ok(())
}
