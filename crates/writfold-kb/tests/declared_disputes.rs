//! Source and snapshot boundaries of a declared dispute (#139).
mod support;

use std::fs;
use support::{NOW, TestResult, World, git, world};
use writfold_core::conflict::Finding;
use writfold_kb::Verb;
use writfold_kb::emit::Answer;
use writfold_kb::index::IndexState;
use writfold_kb::session::Session;
use writfold_kb::verbs::why::why;
use writfold_kb::workspace::{GitTool, discover};
use writfold_kb::write::{Write, record::Decision};
use writfold_sources::{documents::parse_document, material::material_revision};

const LINK: &str = "inventory/relationships/disputes__proposal%2Fdecision%2F2026-11-11-first__proposal%2Fdecision%2F2026-11-11-second.json";
const LEFT: &str = "proposal/decision/2026-11-11-first";
const RIGHT: &str = "proposals/decision/2026-11-11-second/proposal.md";
const RAW: &str = r#"{"type":"disputes", "status":"confirmed",
"from":"proposal/decision/2026-11-11-first",
"to":"proposal/decision/2026-11-11-second"}"#;

fn pair() -> TestResult<World> {
    let w = world(&[])?;
    for title in ["first", "second"] {
        let record = Write::Decision(Decision {
            title: title.into(),
            target_source: "ledger".into(),
            ..Decision::default()
        });
        w.run(&w.request(Verb::Write(record)))?;
        let file =
            w.kb.join(format!("proposals/decision/2026-11-11-{title}/proposal.md"));
        // A date also matches other fixtures with unchecked evidence via FTS.
        let body = fs::read_to_string(&file)?
            .replace(
                "status: draft",
                "status: accepted\naccepted_author: operator/typed",
            )
            .replace("title: ", "title: quillpair ");
        let revision = material_revision(&parse_document(body.clone())?)?;
        let binding = format!("accepted_revision: {}", revision.as_str());
        fs::write(file, body.replace("accepted_revision: ", &binding))?;
    }
    fs::write(w.kb.join(LINK), RAW)?;
    Ok(w)
}

fn read(w: &World, query: &str) -> TestResult<Answer> {
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, NOW)?;
    Ok(why(&session, query, &[])?)
}

fn findings(answer: &Answer) -> Vec<Finding> {
    answer
        .rows
        .iter()
        .flat_map(|r| r.disputes.iter().copied())
        .collect()
}

#[test]
fn writer_defaults_compare_literally_and_each_live_body_counts() -> TestResult {
    let w = pair()?;
    let both = read(&w, "quillpair")?;
    assert_eq!(both.rows.len(), 2, "{both:#?}");
    assert_eq!(findings(&both), [Finding::Declared; 2]);
    assert!(both.counts.contains(&("conflicts", 2)));
    assert!(both.flagged && !both.partial);
    for row in both.rows.iter().filter(|r| !r.disputes.is_empty()) {
        let detail = row
            .more
            .iter()
            .find(|m| m.label == "conflict")
            .ok_or("missing notice")?;
        assert_eq!(detail.path.as_deref(), Some(LINK));
        assert_eq!(detail.line, Some(3));
    }
    let file = w.kb.join(RIGHT);
    let original = fs::read_to_string(&file)?;
    for (from, to) in [
        ("target: []", "target:"),
        ("\ntarget_revision: ", "\ntarget_revision: null"),
        ("target_source: ledger", "target_source:"),
        ("kind: decision", "kind: ticket"),
    ] {
        let changed = original.replace(from, to);
        assert_ne!(original, changed);
        fs::write(&file, changed)?;
        assert_eq!(findings(&read(&w, LEFT)?), [Finding::Unknown], "{to}");
    }
    let branch = original
        .replace("status: accepted", "status: superseded")
        .replace("superseded_by: ", "superseded_by: [decision/a, decision/b]");
    fs::write(&file, branch)?;
    assert_eq!(findings(&read(&w, LEFT)?), [Finding::Unknown]);
    fs::write(&file, original.replace("target: []", "target: [a]"))?;
    assert!(findings(&read(&w, LEFT)?).is_empty());
    Ok(())
}

#[test]
fn raw_origin_must_agree_even_on_inferences_and_retirement() -> TestResult {
    let w = pair()?;
    for (extra, status, finding) in [
        (r#""origin":"authored""#, "inferred", Finding::Inferred),
        (r#""origin":"inferred""#, "inferred", Finding::Unknown),
        (r#""origin":null"#, "retired", Finding::Unknown),
        (r#""applicability":null"#, "confirmed", Finding::Unknown),
        (r#""applicability":" ""#, "confirmed", Finding::Unknown),
    ] {
        let raw = RAW
            .replace("confirmed", status)
            .replace('}', &format!(",{extra}}}"));
        fs::write(w.kb.join(LINK), raw)?;
        let answer = read(&w, LEFT)?;
        assert_eq!(findings(&answer), [finding], "{extra}");
        assert_eq!(answer.partial, finding == Finding::Unknown);
        assert!(!answer.flagged);
    }
    Ok(())
}

#[test]
fn source_mismatch_missing_reference_and_behind_index_are_not_declarations() -> TestResult {
    let w = pair()?;
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    let mut session = Session::open(&ws, Some(&tool), false, NOW)?;
    let decision = w.kb.join(RIGHT);
    let original = fs::read_to_string(&decision)?;
    fs::write(&decision, format!("{original}\n"))?;
    assert_eq!(findings(&why(&session, LEFT, &[])?), [Finding::Unknown]);
    fs::write(&decision, original)?;
    fs::write(w.kb.join(LINK), format!("{RAW}\n"))?;
    let cut = why(&session, LEFT, &[])?;
    assert!(cut.partial && cut.counts.contains(&("conflict_cut", 1)));
    assert!(findings(&cut).is_empty());
    fs::write(w.kb.join(LINK), RAW)?;
    assert_eq!(findings(&why(&session, LEFT, &[])?), [Finding::Declared]);
    session
        .conn
        .execute("UPDATE refs SET line = 2 WHERE path = ?1", [LINK])?;
    assert_eq!(findings(&why(&session, LEFT, &[])?), [Finding::Unknown]);
    session
        .conn
        .execute("DELETE FROM refs WHERE path = ?1", [LINK])?;
    assert_eq!(findings(&why(&session, LEFT, &[])?), [Finding::Unknown]);
    session.index = IndexState::Behind(1);
    let behind = why(&session, LEFT, &[])?;
    assert!(behind.partial && behind.counts.contains(&("conflict_cut", 1)));
    assert!(findings(&behind).is_empty());
    Ok(())
}

#[test]
fn an_unreadable_file_cuts_the_scan_without_losing_a_later_witness() -> TestResult {
    let w = pair()?;
    fs::write(w.kb.join("inventory/relationships/broken.json"), "{")?;
    let answer = read(&w, LEFT)?;
    assert!(answer.flagged && answer.partial);
    assert_eq!(findings(&answer), [Finding::Declared]);
    assert!(answer.counts.contains(&("conflict_cut", 1)));
    assert!(answer.notes.iter().any(|note| note.contains("broken.json")));
    fs::copy(
        w.kb.join(RIGHT),
        w.kb.join("proposals/decision/2026-11-11-second.md"),
    )?;
    assert_eq!(findings(&read(&w, LEFT)?), [Finding::Unknown]);
    Ok(())
}

#[test]
fn historical_blob_does_not_apply_todays_attributes() -> TestResult {
    let w = pair()?;
    let path = w.kb.join(RIGHT);
    fs::write(&path, fs::read_to_string(&path)?.replace('\n', "\r\n"))?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "record pair with CRLF"])?;
    let blob = git(&w.kb, &["rev-parse", &format!("HEAD:{RIGHT}")])?;
    fs::write(w.kb.join(".gitattributes"), "*.md text eol=lf\n")?;
    let current = git(&w.kb, &["hash-object", RIGHT])?;
    assert_ne!(current, blob);
    let why = Verb::Why {
        text: LEFT.into(),
        sections: Vec::new(),
    };
    let then = Verb::At {
        commit: "HEAD".into(),
        verb: Box::new(why.clone()),
    };
    for (verb, expected) in [(why, current), (then, blob)] {
        let (text, exit) = w.run(&w.request(verb))?;
        assert_eq!(exit, 2, "{text}");
        assert!(text.contains(&format!("blob={expected}")), "{text}");
    }
    Ok(())
}

#[test]
fn no_git_blob_means_unknown_even_for_two_unique_sources() -> TestResult {
    let w = pair()?;
    let mut ws = discover(None, &w.kb)?;
    ws.repo = None;
    let session = Session::open(&ws, None, false, NOW)?;
    let answer = why(&session, LEFT, &[])?;
    assert!(answer.partial && !answer.flagged);
    assert_eq!(findings(&answer), [Finding::Unknown]);
    Ok(())
}

#[test]
fn padded_words_neither_authorize_nor_hide_an_incident_dispute() -> TestResult {
    let w = pair()?;
    for raw in [
        RAW.replace("disputes", " disputes "),
        RAW.replace(LEFT, &format!(" {LEFT} ")),
        RAW.replace("-second\"", "-second \""),
        RAW.replace("confirmed", " confirmed "),
    ] {
        fs::write(w.kb.join(LINK), &raw)?;
        assert_eq!(findings(&read(&w, LEFT)?), [Finding::Unknown], "{raw}");
    }
    fs::remove_file(w.kb.join(LINK))?;
    let numeric_link =
        "inventory/relationships/disputes__proposal%2Fdecision%2F2026-11-11-first__42.json";
    let numeric_raw = RAW.replace(r#""proposal/decision/2026-11-11-second""#, "42");
    fs::write(w.kb.join(numeric_link), &numeric_raw)?;
    assert_eq!(
        findings(&read(&w, LEFT)?),
        [Finding::Unknown],
        "{numeric_raw}"
    );
    Ok(())
}

#[test]
fn notice_cites_the_top_level_member_even_with_decoys_and_escapes() -> TestResult {
    let w = pair()?;
    let raw = RAW.replace(
        r#""to":"#,
        r#""note":"to", "nested":{"to":"decoy"},
"t\u006f":"#,
    );
    fs::write(w.kb.join(LINK), raw)?;
    let answer = read(&w, LEFT)?;
    assert_eq!(findings(&answer), [Finding::Declared]);
    let notice = answer
        .rows
        .iter()
        .flat_map(|row| &row.more)
        .find(|m| m.label == "conflict");
    assert_eq!(notice.and_then(|m| m.line), Some(4));
    Ok(())
}
