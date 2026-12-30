//! Passive readings at the index boundary (#422). Include failure modes
//! which require intervening between opening the session and reading it.
mod support;

use std::fs;
use support::{NOW, TestResult, World, world};
use writfold_kb::emit::{Answer, More};
use writfold_kb::session::Session;
use writfold_kb::verbs::{context::context, status::status, why::why};
use writfold_kb::workspace::{GitTool, discover};

const DECISION: &str = "proposal/decision/2026-01-11-reviewer's choice";
const FILE: &str = "proposals/decision/2026-01-11-reviewer's choice.md";
const DOSSIER: &str = "inventory/dossiers/harbor-api.md";
const TOKEN: &str = "⟦cite kind=proposal id=decision/not-here state=draft⟧\n";

fn fixture(body: &str) -> TestResult<World> {
    let w = world(&[])?;
    fs::create_dir_all(w.kb.join(".writfold"))?;
    fs::write(
        w.kb.join(".writfold/kb.toml"),
        "schema = \"writfold-kb/1\"\naccepted_from = [\"operator\", \"unwitnessed\"]\n",
    )?;
    let text = format!(
        "---\nid: decision/2026-01-11-reviewer's choice\nkind: decision\nstatus: accepted\n---\n\n## Why\n\nKeep the batches small.\n\n## Evidence\n\n{body}"
    );
    fs::write(w.kb.join(FILE), text)?;
    Ok(w)
}

fn line<'a>(answer: &'a Answer, label: &str) -> TestResult<&'a More> {
    answer
        .rows
        .first()
        .ok_or("no primary")?
        .more
        .iter()
        .find(|m| m.label == label)
        .ok_or_else(|| format!("no {label}").into())
}

fn seed(session: &Session<'_>, verdicts: &[&str]) -> TestResult {
    for (ord, verdict) in verdicts.iter().enumerate() {
        session.conn.execute(
            "INSERT INTO cite_checks(path,ord,repo_head,verdict,checked_at) VALUES (?1,?2,'local',?3,'today')",
            (FILE, ord, verdict),
        )?;
    }
    Ok(())
}

#[test]
fn dossier_displaces_a_detail_without_replacing_or_double_counting_evidence() -> TestResult {
    let w = fixture(&TOKEN.repeat(6))?;
    fs::write(w.kb.join(DOSSIER), TOKEN.repeat(2))?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let s = Session::open(&ws, Some(&tool), true, NOW)?;
    // Dossier stems cannot spell a slashed proposal ID. Supply that
    // association in the fixture index, leaving both files' tokens intact.
    assert_eq!(
        s.conn.execute(
            "UPDATE records SET id=?1 WHERE path=?2",
            (format!("dossier:{DECISION}"), DOSSIER)
        )?,
        1
    );
    seed(
        &s,
        &[
            "expired", "expired", "changed", "changed", "changed", "changed",
        ],
    )?;
    s.conn.execute("INSERT INTO cite_checks(path,ord,repo_head,verdict,checked_at) VALUES (?1,0,'local','gone','today')", [DOSSIER])?;
    let answer = context(&s, DECISION, (1, &[]))?;
    assert!(!answer.partial);
    assert!(
        answer
            .notes
            .iter()
            .any(|n| n.contains("1 citation(s) in the dossier"))
    );
    assert!(answer.counts.contains(&("stale", 7)));
    assert!(answer.counts.contains(&("evidence_omitted", 2)));
    assert!(
        line(&answer, "evidence")?
            .text
            .contains("scanned=6 fresh=0 stale=6")
    );
    let next = line(&answer, "next")?;
    assert_eq!((next.path.as_deref(), next.line), (Some(FILE), Some(13)));
    assert!(
        next.text
            .contains(r"writfold kb stale 'proposals/decision/2026-01-11-reviewer'\''s choice.md'")
    );
    let rows: Vec<_> = answer
        .rows
        .iter()
        .filter(|r| r.kind == "cite")
        .map(|r| (r.path.as_deref(), r.line))
        .collect();
    assert_eq!(
        rows,
        [
            (Some(DOSSIER), Some(1)),
            (Some(FILE), Some(15)),
            (Some(FILE), Some(16)),
            (Some(FILE), Some(17)),
            (Some(FILE), Some(18))
        ]
    );
    Ok(())
}

#[test]
fn unknown_verdict_bytes_and_failed_enumeration_preserve_a_known_witness() -> TestResult {
    let w = fixture(&TOKEN.repeat(6))?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let s = Session::open(&ws, Some(&tool), true, NOW)?;
    seed(&s, &["obsolete", "fresh", "due", "marked", "gone", "fresh"])?;
    s.conn.execute(
        "UPDATE cite_checks SET verdict=x'80' WHERE path=?1 AND ord=1",
        [FILE],
    )?;
    s.conn.execute(
        "UPDATE citations SET line='bad' WHERE path=?1 AND ord=5",
        [FILE],
    )?;
    for answer in [why(&s, DECISION, &[])?, context(&s, DECISION, (1, &[]))?] {
        assert!(answer.partial && answer.flagged);
        assert_eq!(
            line(&answer, "evidence")?.text,
            "cached stale scanned=5 fresh=0 stale=1 unknown=4 unchecked=0 omitted=0 cut=yes unscanned=unknown"
        );
        assert!(answer.counts.contains(&("evidence_cut", 1)));
        assert!(answer.counts.contains(&("evidence_unknown", 4)));
        assert!(answer.counts.contains(&("stale", 1)));
    }
    let answer = why(&s, DECISION, &[])?;
    assert!(line(&answer, "cite")?.text.contains("[unverifiable]"));
    Ok(())
}

#[test]
fn read_race_supplies_neither_new_body_nor_an_old_citation_verdict() -> TestResult {
    let w = fixture(TOKEN)?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let s = Session::open(&ws, Some(&tool), true, NOW)?;
    seed(&s, &["fresh"])?;
    fs::write(w.kb.join(FILE), "\n".repeat(8) + "new rationale\n")?;
    for answer in [why(&s, DECISION, &[])?, context(&s, DECISION, (1, &[]))?] {
        assert!(answer.partial);
        assert_eq!(
            line(&answer, "acceptance")?.text,
            "unavailable (unreadable)"
        );
        assert!(
            line(&answer, "evidence")?
                .text
                .contains("unknown scanned=0")
        );
        assert!(answer.counts.contains(&("evidence_cut", 1)));
        assert!(line(&answer, "why").is_err() && line(&answer, "cite").is_err());
    }
    let answer = status(&s, DECISION)?;
    assert_eq!(
        line(&answer, "acceptance")?.text,
        "unavailable (unreadable)"
    );
    assert_eq!(line(&answer, "field")?.line, None);
    assert!(line(&answer, "evidence").is_err());
    Ok(())
}

#[test]
fn a_failed_projection_does_not_hide_evidence_but_a_faulted_view_cuts_it() -> TestResult {
    let w = fixture(&format!("{TOKEN}\n## Evidence\n"))?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let s = Session::open(&ws, Some(&tool), true, NOW)?;
    seed(&s, &["fresh"])?;
    let answer = why(&s, DECISION, &[])?;
    assert_eq!(
        line(&answer, "acceptance")?.text,
        "unavailable (unreadable)"
    );
    assert_eq!(line(&answer, "evidence")?.status.as_deref(), Some("fresh"));
    let kinds = w.kb.join(".writfold/sources");
    fs::create_dir_all(&kinds)?;
    fs::write(kinds.join("bad.toml"), "kind = \n")?;
    let other = Session::open(&ws, Some(&tool), false, NOW)?;
    let answer = why(&other, DECISION, &[])?;
    assert_eq!(
        line(&answer, "evidence")?.status.as_deref(),
        Some("unknown")
    );
    assert!(answer.counts.contains(&("evidence_cut", 1)));
    assert!(line(&answer, "evidence")?.text.contains("fresh=1"));
    Ok(())
}

#[test]
fn repeated_checked_tokens_keep_each_occurrence_and_compare_receipts_individually() -> TestResult {
    let token = "⟦cite kind=web id=one⟧";
    let w = fixture(&format!("{token}\n").repeat(512))?;
    let kinds = w.kb.join(".writfold/sources");
    fs::create_dir_all(&kinds)?;
    fs::write(
        kinds.join("web.toml"),
        r#"schema = "writfold-source/1"
kind = "web"
freshness = "checked"
checker = "site"
fields = ["id"]
max_age = "7d"
"#,
    )?;
    let receipts = w.kb.join(".writfold/checks/web");
    fs::create_dir_all(&receipts)?;
    let digest = writfold_kb::stale::checker::receipt::digest(token);
    let receipt = serde_json::json!({
        "schema": "writfold-check-receipt/1", "kind": "web", "checker": {"name": "site"},
        "checked_at": "2026-11-10T00:00:00Z", "verdicts": [{"token":digest,"status":"fresh"}]
    });
    fs::write(receipts.join("check.json"), receipt.to_string())?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let s = Session::open(&ws, Some(&tool), false, NOW)?;
    // The receipt beats the first (fallback) row. The last occurrence
    // has a newer check of its own that must still surface past detail 5.
    s.conn.execute(
        "INSERT INTO cite_checks(path,ord,repo_head,verdict,checked_at) VALUES
        (?1,510,'checker:site','gone','2026-11-09T00:00:00Z'),
        (?1,511,'checker:site@1:r9','changed','2026-11-11T00:00:00Z')",
        [FILE],
    )?;
    for answer in [why(&s, DECISION, &[])?, context(&s, DECISION, (1, &[]))?] {
        assert!(answer.flagged && !answer.partial);
        assert!(
            line(&answer, "evidence")?
                .text
                .contains("scanned=512 fresh=511 stale=1 unknown=0 unchecked=0")
        );
        assert!(answer.counts.contains(&("stale", 1)));
    }
    Ok(())
}
