//! `kb why PATH:LINE` (#1405, RFC `2026-12-30-why-path-line`):
//! - exact commit match joins Git blame, indexed commit-seal provenance,
//!   KB decisions citing the path, and gate receipts covering the path;
//! - commits made outside the harness say `"no record: this does not show a person wrote it"`;
//! - rewritten history resolves via hunk content digest (amend/rebase/cherry-pick)
//!   and via commit-stand-in `stands_for` hop records (naming the hop);
//! - stale index yields `stale-index` and emits an explicit behind warning.
mod support;

use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use support::{NOW, TestResult, World, git, indexed, world};
use writfold_kb::provenance::{
    ATTRIBUTED, CallRef, ProvenanceHunk, ProvenanceRecord, UNATTRIBUTED, encode,
};
use writfold_kb::{Request, Verb};

fn sha256_prefixed(text: &str) -> String {
    let mut hex = String::new();
    for b in Sha256::digest(text.as_bytes()) {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    format!("sha256:{hex}")
}

fn head_sha(repo: &Path) -> TestResult<String> {
    let out = std::process::Command::new("git")
        .current_dir(repo)
        .args(["rev-parse", "HEAD"])
        .output()?;
    if !out.status.success() {
        return Err("git rev-parse HEAD failed".into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn run_why_exit(w: &World, arg: &str, want_exit: u8) -> TestResult<String> {
    let req = Request {
        verb: Verb::Why {
            text: arg.to_owned(),
            sections: Vec::new(),
        },
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    let out = writfold_kb::run(&req)?;
    assert_eq!(out.exit, want_exit, "kb why {arg} failed:\n{}", out.text);
    Ok(out.text)
}

fn run_why(w: &World, arg: &str) -> TestResult<String> {
    run_why_exit(w, arg, 0)
}

fn write_prov(
    w: &World,
    run_dir: &str,
    commit: &str,
    rec: &ProvenanceRecord,
) -> TestResult<String> {
    let rel = format!("{run_dir}/provenance/{commit}.json");
    let full = w.kb.join(&rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full, encode(rec))?;
    Ok(rel)
}

fn setup_base_world() -> TestResult<(World, String, String)> {
    let w = world(&[])?;
    let run_id = "run-20261230T090000Z-abc123";
    let run_dir = format!("runs/2026-12/{run_id}");
    fs::create_dir_all(w.kb.join(&run_dir).join("gates"))?;
    fs::write(
        w.kb.join(&run_dir).join("manifest.json"),
        format!(
            "{{\"schema_version\":1,\"run_id\":\"{run_id}\",\"task\":\"provenance\",\"project\":\"harbor\",\"mode\":\"authoring\",\"created\":\"2026-12-30T09:00:00Z\",\"state\":\"open\"}}\n"
        ),
    )?;
    // Code file committed at C1.
    fs::create_dir_all(w.code.join("src"))?;
    fs::write(
        w.code.join("src/lib.rs"),
        "// hand header\npub fn answer() -> u32 {\n    42\n}\n",
    )?;
    git(&w.code, &["add", "src/lib.rs"])?;
    git(&w.code, &["commit", "-qm", "add answer"])?;
    let c1 = head_sha(&w.code)?;

    // Provenance record for C1: line 1 unattributed, lines 2..=4 attributed to call #7.
    let body = "pub fn answer() -> u32 {\n    42\n}\n";
    let rec = ProvenanceRecord {
        commit: c1.clone(),
        repo: Some("code".into()),
        run: Some(run_id.into()),
        step: Some("implement".into()),
        session: Some("s-1".into()),
        stands_for: None,
        truncated: false,
        hunks: vec![
            ProvenanceHunk {
                path: "src/lib.rs".into(),
                start_line: 1,
                end_line: 1,
                digest: sha256_prefixed("// hand header\n"),
                attribution: UNATTRIBUTED.into(),
                calls: Vec::new(),
                note: Some("person or unseen command".into()),
            },
            ProvenanceHunk {
                path: "src/lib.rs".into(),
                start_line: 2,
                end_line: 4,
                digest: sha256_prefixed(body),
                attribution: ATTRIBUTED.into(),
                calls: vec![CallRef {
                    session: "s-1".into(),
                    call: 7,
                    agent: "main".into(),
                }],
                note: None,
            },
        ],
    };
    write_prov(&w, &run_dir, &c1, &rec)?;

    // Decision citing src/lib.rs.
    fs::create_dir_all(w.kb.join("proposals/adr"))?;
    fs::write(
        w.kb.join("proposals/adr/001-answer.md"),
        format!(
            "---\nid: adr/001-answer\ntitle: Return 42\nstatus: accepted\ndecided_by: owner\nupdated: 2026-12-30\n---\n\n## Decision\n\nSee ⟦cite kind=code repo=code rev={c1} path=src/lib.rs L=2-4⟧.\n"
        ),
    )?;
    // Gate receipt covering src/**.
    fs::write(
        w.kb.join(&run_dir)
            .join("gates/unit-20261230T090500Z-112233.json"),
        format!(
            "{{\"schema\":\"writfold-gate-receipt/1\",\"gate\":\"unit\",\"run\":\"{run_id}\",\"subject\":{{\"repo\":\"code\",\"commit\":\"{c1}\",\"scope\":[\"src/**\"]}},\"result\":{{\"outcome\":\"satisfied\"}}}}\n"
        ),
    )?;
    indexed(&w)?;
    Ok((w, run_dir, c1))
}

#[test]
fn exact_commit_joins_blame_provenance_decision_and_gate_receipt() -> TestResult {
    let (w, run_dir, c1) = setup_base_world()?;
    let out = run_why(&w, "src/lib.rs:3")?;
    assert!(out.contains(&c1[..12]), "missing commit:\n{out}");
    assert!(out.contains("hunk-level at commit seal time"), "{out}");
    assert!(out.contains("current"), "{out}");
    assert!(out.contains("run-20261230T090000Z-abc123"), "{out}");
    assert!(out.contains("session s-1 call #7 (agent main)"), "{out}");
    assert!(out.contains("hunk src/lib.rs:2-4"), "{out}");
    assert!(
        out.contains(&format!("{run_dir}/provenance/{c1}.json")),
        "{out}"
    );
    assert!(
        out.contains("proposal/adr/001-answer"),
        "missing decision:\n{out}"
    );
    assert!(
        out.contains("gate unit [satisfied]"),
        "missing gate receipt:\n{out}"
    );

    // Line 1 is the unattributed hunk (not attributed to call #7).
    let line1 = run_why(&w, "src/lib.rs:1")?;
    assert!(
        line1.contains("hunk src/lib.rs:1-1 (unattributed)"),
        "{line1}"
    );
    assert!(line1.contains("person or unseen command"), "{line1}");
    assert!(!line1.contains("call #7"), "{line1}");
    Ok(())
}

#[test]
fn commit_outside_harness_says_no_record_never_claims_person() -> TestResult {
    let (w, _, _) = setup_base_world()?;
    fs::write(w.code.join("src/external.rs"), "pub fn ext() {}\n")?;
    git(&w.code, &["add", "src/external.rs"])?;
    git(&w.code, &["commit", "-qm", "external commit"])?;

    let out = run_why(&w, "src/external.rs:1")?;
    assert!(
        out.contains("no record: this does not show a person wrote it"),
        "expected unrecorded warning:\n{out}"
    );
    assert!(out.contains("unrecorded"), "{out}");
    assert!(out.contains("hunk-level at commit seal time"), "{out}");
    Ok(())
}

#[test]
fn rewritten_history_matches_by_content_digest_and_by_stand_in_hop() -> TestResult {
    let (w, run_dir, c1) = setup_base_world()?;
    // Amend C1 with a different message so SHA changes while the whole hunk bytes stay identical.
    // To match the whole commit hunk digest, write a single-hunk file and amend it.
    fs::write(
        w.code.join("src/kept.rs"),
        "pub fn kept() -> i32 {\n    7\n}\n",
    )?;
    git(&w.code, &["add", "src/kept.rs"])?;
    git(&w.code, &["commit", "-qm", "orig kept"])?;
    let orig = head_sha(&w.code)?;
    let rec = ProvenanceRecord {
        commit: orig.clone(),
        repo: Some("code".into()),
        run: Some("run-20261230T090000Z-abc123".into()),
        step: Some("step-kept".into()),
        session: Some("s-2".into()),
        stands_for: None,
        truncated: false,
        hunks: vec![ProvenanceHunk {
            path: "src/kept.rs".into(),
            start_line: 1,
            end_line: 3,
            digest: sha256_prefixed("pub fn kept() -> i32 {\n    7\n}\n"),
            attribution: ATTRIBUTED.into(),
            calls: vec![CallRef {
                session: "s-2".into(),
                call: 11,
                agent: "main".into(),
            }],
            note: None,
        }],
    };
    write_prov(&w, &run_dir, &orig, &rec)?;
    indexed(&w)?;

    // Amend the commit (new commit SHA, identical hunk bytes).
    git(&w.code, &["commit", "--amend", "-qm", "amended kept"])?;
    let amended = head_sha(&w.code)?;
    assert_ne!(amended, orig);
    let moved = run_why(&w, "src/kept.rs:2")?;
    assert!(moved.contains("moved-by-content"), "{moved}");
    assert!(
        moved.contains("session s-2 call #11 (agent main)"),
        "{moved}"
    );

    // Rewrite bytes so digest no longer matches, then record a commit-stand-in hop to `c1`.
    fs::write(
        w.code.join("src/lib.rs"),
        "// rewritten header\npub fn answer() -> u32 {\n    43\n}\n",
    )?;
    git(&w.code, &["add", "src/lib.rs"])?;
    git(&w.code, &["commit", "-qm", "rebased rewrite"])?;
    let rewritten = head_sha(&w.code)?;
    let hop = ProvenanceRecord {
        commit: rewritten.clone(),
        repo: Some("code".into()),
        run: Some("run-20261230T090000Z-abc123".into()),
        step: None,
        session: None,
        stands_for: Some(c1.clone()),
        truncated: false,
        hunks: Vec::new(),
    };
    let hop_path = write_prov(&w, &run_dir, &rewritten, &hop)?;
    indexed(&w)?;

    let via_hop = run_why(&w, "src/lib.rs:3")?;
    assert!(via_hop.contains("moved-by-hop"), "{via_hop}");
    assert!(
        via_hop.contains(&format!(
            "commit {} stands for {}",
            &rewritten[..12],
            &c1[..12]
        )),
        "hop must be named:\n{via_hop}"
    );
    assert!(via_hop.contains(&hop_path), "{via_hop}");
    assert!(
        via_hop.contains("session s-1 call #7 (agent main)"),
        "{via_hop}"
    );
    Ok(())
}

#[test]
fn stale_index_warns_and_never_certifies_current() -> TestResult {
    let (w, _, _) = setup_base_world()?;
    // Find the SQLite index file and hold a write transaction so Session::open sees IndexState::Behind.
    let idx_dir = w.kb.join(".git/writfold");
    let db_path = fs::read_dir(&idx_dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "sqlite"))
        .ok_or("no sqlite index file found")?;
    // Touch a tracked KB file so the index is genuinely behind when the lock is held.
    fs::write(w.kb.join("docs_dirty.md"), "dirty\n")?;
    let conn = rusqlite::Connection::open(&db_path)?;
    conn.execute_batch("BEGIN IMMEDIATE;")?;
    let out = run_why_exit(&w, "src/lib.rs:3", 2)?;
    conn.execute_batch("ROLLBACK;")?;

    assert!(out.contains("stale-index"), "expected stale-index:\n{out}");
    assert!(
        out.contains("index is behind"),
        "expected stale-index warning:\n{out}"
    );
    assert!(
        out.contains("index behind"),
        "known_author(StaleIndex) must mark the provenance row behind:\n{out}"
    );
    Ok(())
}
