//! A second session can refresh the same SQLite file before a decision read
//! or between the read and rendering its trailer (#422, #139).
mod support;

use std::fs;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::emit::Answers as _;
use writfold_kb::emit::{Answer, Frame};
use writfold_kb::index::{IndexState, query};
use writfold_kb::session::Session;
use writfold_kb::verbs::{context::context, status::status, why::why};
use writfold_kb::workspace::{GitTool, discover};
use writfold_sources::{documents::parse_document, material::material_revision};

const LEFT: &str = "proposal/decision/batch";
const LINK: &str = "inventory/relationships/disputes__proposal%2Fdecision%2Fbatch__proposal%2Fdecision%2Fsingle.json";
const DISPUTE: &str = r#"{"type":"disputes","status":"explicit",
"from":"proposal/decision/batch","to":"proposal/decision/single"}"#;

fn pair() -> TestResult<World> {
    let w = world(&[])?;
    for name in ["batch", "single"] {
        let dir = w.kb.join(format!("proposals/decision/{name}"));
        fs::create_dir(&dir)?;
        let body = format!(
            "---\nid: decision/{name}\nkind: decision\ntitle: {name}\nstatus: accepted\n\
             accepted_author: operator/typed\ntarget_source: ledger\nworkflow_version: 3\naccepted_revision: \n---\n\n## Why\n\nPrefer {name}.\n"
        );
        let revision = material_revision(&parse_document(body.clone())?)?;
        let binding = format!("accepted_revision: {}", revision.as_str());
        fs::write(
            dir.join("proposal.md"),
            body.replace("accepted_revision: ", &binding),
        )?;
    }
    git(&w.kb, &["add", "-A"])?;
    git(
        &w.kb,
        &["commit", "-qm", "two accepted decisions, no dispute"],
    )?;
    Ok(w)
}

fn answers(session: &Session<'_>) -> TestResult<[(&'static str, Answer); 3]> {
    Ok([
        ("why", why(session, LEFT, &[])?),
        ("context", context(session, LEFT, (1, &[]))?),
        ("status", status(session, LEFT)?),
    ])
}

fn frame(verb: &str) -> Frame {
    Frame {
        verb: verb.into(),
        args: vec![LEFT.into()],
        budget: 1000,
        cursor: None,
        json: true,
    }
}

#[test]
fn an_in_place_refresh_cannot_supply_a_dispute_or_binding_under_the_old_pin() -> TestResult {
    let w = pair()?;
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let a = Session::open(&ws, Some(&tool), false, NOW)?;
    let before = why(&a, LEFT, &[])?;
    assert!(!before.flagged && !before.partial, "{before:#?}");
    assert!(
        before
            .rows
            .iter()
            .flat_map(|r| &r.more)
            .any(|m| m.label == "acceptance" && m.status.as_deref() == Some("unchanged"))
    );
    fs::write(w.kb.join(LINK), DISPUTE)?;
    let b = Session::open(&ws, Some(&tool), false, NOW)?;
    assert_eq!(b.index, IndexState::Refreshed(1));
    assert_ne!(a.pin, b.pin);
    let current = why(&b, LEFT, &[])?;
    assert!(current.counts.contains(&("conflicts", 1)), "{current:#?}");
    for (verb, answer) in answers(&a)? {
        let output = a.emit(&answer, &frame(verb))?;
        assert!(answer.partial && answer.rows.is_empty(), "{}", output.text);
        assert!(!answer.flagged && answer.counts.is_empty());
        assert_eq!(output.exit, 2);
        let json: serde_json::Value = serde_json::from_str(&output.text)?;
        assert_eq!(json["trailer"]["coverage"], "partial");
        assert_eq!(json["trailer"]["answer"], "unknown");
        assert_eq!(json["trailer"]["reason"], "index-pin-unavailable");
        assert_eq!(json["trailer"]["kb"], a.pin.label());
        assert_eq!(json["trailer"]["records_examined"], 0);
        assert!(!answer.notes.is_empty());
    }
    assert!(a.conn.is_autocommit());
    Ok(())
}

#[test]
fn a_missing_stored_pin_is_not_an_in_memory_index() -> TestResult {
    let w = pair()?;
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, NOW)?;
    session
        .conn
        .execute("DELETE FROM meta WHERE key = 'pin'", [])?;
    for (verb, answer) in answers(&session)? {
        let frame = Frame {
            json: false,
            ..frame(verb)
        };
        let output = session.emit(&answer, &frame)?;
        assert_eq!(output.exit, 2, "{}", output.text);
        assert!(output.text.contains("coverage=partial records=0/0"));
        assert!(output.text.contains("retry the command"));
        assert!(answer.rows.is_empty());
    }
    Ok(())
}

#[test]
fn a_behind_index_can_still_answer_at_its_stored_pin() -> TestResult {
    let w = pair()?;
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let holder = Session::open(&ws, Some(&tool), false, NOW)?;
    holder.conn.execute_batch("BEGIN IMMEDIATE")?;
    fs::write(w.kb.join(LINK), DISPUTE)?;
    let behind = Session::open(&ws, Some(&tool), false, NOW)?;
    assert_eq!(behind.index, IndexState::Behind(1));
    assert_eq!(behind.pin, holder.pin);
    for (verb, answer) in answers(&behind)? {
        assert!(answer.partial && !answer.flagged, "{verb}");
        assert!(answer.rows.iter().any(|r| r.id == LEFT));
        assert!(answer.counts.contains(&("acceptance_unavailable", 1)));
        assert_eq!(behind.emit(&answer, &frame(verb))?.exit, 2);
    }
    holder.conn.execute_batch("ROLLBACK")?;
    Ok(())
}

#[test]
fn a_refresh_after_the_read_cannot_change_its_trailer() -> TestResult {
    let w = pair()?;
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let a = Session::open(&ws, Some(&tool), false, NOW)?;
    let prior = answers(&a)?;
    let (_, total, _) = query::scope(&a.conn)?;
    fs::write(w.kb.join(LINK), DISPUTE)?;
    let b = Session::open(&ws, Some(&tool), false, NOW)?;
    assert_eq!(b.index, IndexState::Refreshed(1));
    assert_eq!(query::scope(&a.conn)?.1, total + 1);
    for (verb, answer) in prior {
        let output = a.emit(&answer, &frame(verb))?;
        assert_eq!(output.exit, 0, "{}", output.text);
        let json: serde_json::Value = serde_json::from_str(&output.text)?;
        assert_eq!(json["trailer"]["records_total"], total, "{verb}");
        assert_eq!(json["trailer"]["kb"], a.pin.label());
    }
    Ok(())
}
