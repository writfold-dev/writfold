//! #1736 tests: whole-file write, delete, move, multi-file changes, duplicate
//! cell refusal, non-overwriting move, torn-change journal lines, and read-only
//! startup recovery.
use super::*;
use crate::journal::{FileJournal, change};
use writfold_harness::id::AgentId;

fn change_call(id: u64, subject: &str, args: serde_json::Value) -> Call {
    Call {
        subject: subject.into(),
        args: args.to_string(),
        ..call(id, "", "")
    }
}

#[test]
fn write_delete_and_move_enforce_preimages_and_whole_views() -> TestResult {
    let (_dir, edit) = tool("wdm-1736")?;
    // Whole-file write of an absent file creates it without prior read.
    let created = crate::tools::done(
        &edit,
        &change_call(
            1,
            "src/new.rs",
            serde_json::json!({"write": "fn new() {}\n"}),
        ),
    );
    assert_eq!(created.status, Status::Ok, "{}", created.text);
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("src/new.rs")).map_err(|e| e.to_string())?,
        "fn new() {}\n"
    );
    // Whole-file write over existing file without view is refused naming read.
    let refused_w = crate::tools::done(
        &edit,
        &change_call(2, "src/a.rs", serde_json::json!({"write": "replaced\n"})),
    );
    assert_eq!(refused_w.status, Status::Error, "{}", refused_w.text);
    assert!(
        refused_w.text.contains("read src/a.rs"),
        "{}",
        refused_w.text
    );
    // Delete without whole view is refused naming read.
    let refused_d = crate::tools::done(
        &edit,
        &change_call(3, "src/a.rs", serde_json::json!({"delete": true})),
    );
    assert_eq!(refused_d.status, Status::Error, "{}", refused_d.text);
    assert!(
        refused_d.text.contains("read src/a.rs"),
        "{}",
        refused_d.text
    );

    // Move onto an existing target is refused whole; move onto absent target succeeds.
    let move_exists = crate::tools::done(
        &edit,
        &change_call(4, "src/a.rs", serde_json::json!({"move": "src/new.rs"})),
    );
    assert_eq!(move_exists.status, Status::Error, "{}", move_exists.text);
    assert!(edit.tree.join("src/a.rs").exists());
    let moved = crate::tools::done(
        &edit,
        &change_call(5, "src/new.rs", serde_json::json!({"move": "src/moved.rs"})),
    );
    assert_eq!(moved.status, Status::Ok, "{}", moved.text);
    assert!(!edit.tree.join("src/new.rs").exists());
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("src/moved.rs")).map_err(|e| e.to_string())?,
        "fn new() {}\n"
    );

    // After whole read, delete succeeds.
    read_it(&edit, 6)?;
    let deleted = crate::tools::done(
        &edit,
        &change_call(7, "src/a.rs", serde_json::json!({"delete": true})),
    );
    assert_eq!(deleted.status, Status::Ok, "{}", deleted.text);
    assert!(!edit.tree.join("src/a.rs").exists());
    Ok(())
}

#[test]
fn duplicate_cells_and_move_collision_in_changes_are_refused_whole() -> TestResult {
    let (_dir, edit) = tool("dup-1736")?;
    let before = text(&edit);
    // Move onto a file another entry writes -> refused whole, zero bytes written.
    let collide = change_call(
        1,
        "2 files",
        serde_json::json!({
            "changes": [
                {"path": "src/b.rs", "create": "b\n"},
                {"path": "src/a.rs", "move": "src/b.rs"}
            ]
        }),
    );
    let out = crate::tools::done(&edit, &collide);
    assert_eq!(out.status, Status::Error, "{}", out.text);
    assert!(out.text.contains("more than once"), "{}", out.text);
    assert!(!edit.tree.join("src/b.rs").exists());
    assert_eq!(text(&edit), before);

    // Move onto self -> refused whole.
    let self_move = change_call(2, "src/a.rs", serde_json::json!({"move": "src/a.rs"}));
    let out2 = crate::tools::done(&edit, &self_move);
    assert_eq!(out2.status, Status::Error, "{}", out2.text);
    assert_eq!(text(&edit), before);
    Ok(())
}

#[test]
fn counted_journal_lines_zero_for_single_file_two_for_multi_file() -> TestResult {
    let (_dir, edit) = tool("journal-count-1736")?;
    let jpath = edit.tree.join(".git/test-change.jsonl");
    std::fs::create_dir_all(jpath.parent().ok_or("parent")?).map_err(|e| e.to_string())?;
    let (file, _) = FileJournal::open(&jpath).map_err(|e| e.to_string())?;
    edit.seen.attach_journal(file.log());

    // Single-file splice writes 0 change journal lines.
    let single = crate::tools::done(&edit, &call(1, "z = 9", "z = 10"));
    assert_eq!(single.status, Status::Ok, "{}", single.text);
    let after_single = std::fs::read_to_string(&jpath).map_err(|e| e.to_string())?;
    assert!(!after_single.contains("change_open"), "{after_single}");

    // Multi-file `changes` writes 2 lines (change_open + change_closed), no file bytes.
    let secret = "UNIQUE_BODY_NEVER_IN_JOURNAL_1736";
    let multi = change_call(
        2,
        "2 files",
        serde_json::json!({
            "changes": [
                {"path": "src/a.rs", "before": "x = 5", "after": "x = 6"},
                {"path": "src/b.rs", "create": secret}
            ]
        }),
    );
    let out = crate::tools::done(&edit, &multi);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    let log_text = std::fs::read_to_string(&jpath).map_err(|e| e.to_string())?;
    let opens = log_text.matches("\"change_open\"").count();
    let closes = log_text.matches("\"change_closed\"").count();
    assert_eq!((opens, closes), (1, 1), "{log_text}");
    assert!(
        !log_text.contains(secret),
        "journal must store digests only"
    );
    Ok(())
}

#[test]
fn torn_startup_recovery_writes_nothing_and_reports_what_holds_new_text() -> TestResult {
    let (_dir, edit) = tool("recover-1736")?;
    let a = std::fs::canonicalize(edit.tree.join("src/a.rs")).map_err(|e| e.to_string())?;
    let b = edit.tree.join("src/b.rs");
    let a_new = b"let x = 9;\nlet y = 5;\nlet z = 9;\n";
    let b_new = b"created-b\n";
    // Simulate stop after file 1 (`src/a.rs`) was written and before file 2 (`src/b.rs`).
    std::fs::write(&a, a_new).map_err(|e| e.to_string())?;
    let open = change::OpenChange {
        call: CallId(42),
        agent: AgentId::MAIN,
        cells: vec![
            change::CellDigest {
                path: "src/a.rs".into(),
                canonical: a.display().to_string(),
                before: Some(hex(&digest(b"let x = 5;\nlet y = 5;\nlet z = 9;\n"))),
                after: Some(hex(&digest(a_new))),
                whole: true,
            },
            change::CellDigest {
                path: "src/b.rs".into(),
                canonical: b.display().to_string(),
                before: None,
                after: Some(hex(&digest(b_new))),
                whole: true,
            },
        ],
    };
    let (notice, recovered) = change::recover(&open);
    // Recovery wrote nothing to disk: src/b.rs is still absent, src/a.rs unchanged.
    assert!(!b.exists(), "recovery must write nothing to disk");
    assert_eq!(std::fs::read(&a).map_err(|e| e.to_string())?, a_new);
    assert!(
        notice.contains("hold the new text")
            && notice.contains("src/a.rs")
            && notice.contains("src/b.rs")
            && notice.contains("as before"),
        "{notice}"
    );
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].canonical, a);
    assert_eq!(
        recovered[0].digest.as_deref(),
        Some(digest(a_new).as_slice())
    );
    Ok(())
}

#[test]
fn move_target_created_in_between_never_overwrites_1736() -> TestResult {
    let (_dir, edit) = tool("move-race-1736")?;
    let dst = edit.tree.join("src/existing.rs");
    std::fs::write(&dst, "untouched\n").map_err(|e| e.to_string())?;
    let out = crate::tools::done(
        &edit,
        &change_call(
            1,
            "src/a.rs",
            serde_json::json!({"move": "src/existing.rs"}),
        ),
    );
    assert_eq!(out.status, Status::Error, "{}", out.text);
    assert_eq!(
        std::fs::read_to_string(&dst).map_err(|e| e.to_string())?,
        "untouched\n"
    );
    assert!(edit.tree.join("src/a.rs").exists());
    Ok(())
}
