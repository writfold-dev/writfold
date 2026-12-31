//! Unit & wiring tests for `/undo` (#1739), unified `admit_cell` (#1737),
//! `stands_after` (#1737), and `turn::op::judge_op` performer boundary (#1744).
use super::*;
use crate::journal::change::{CellDigest, OpenChange, recover_after};
use crate::tools::edit::perform;
use crate::tools::edit::undo::{COPY_CAP_BYTES, Preimage, UndoStore};
use std::os::unix::fs::MetadataExt;
use writfold_core::native::change::Stands;
use writfold_harness::claim::Claims;
use writfold_harness::id::{AgentId, CallId};
use writfold_harness::tool::{Allowed, Call, Kind, Status};
use writfold_harness::wants::{Act, Unread, Want};

fn write_call(id: u64, subject: &str, args: &str) -> Call {
    Call {
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: "edit".into(),
        kind: Kind::Write,
        subject: subject.into(),
        args: args.into(),
        net: false,
        shows: Vec::new(),
        commit: None,
    }
}

#[test]
fn undo_hard_links_preimage_and_restores_four_files() -> Result<(), String> {
    let (_guard, edit) = tool("undo-four")?;
    for (name, body) in [
        ("a.txt", "alpha\n"),
        ("b.txt", "beta\n"),
        ("c.txt", "gamma\n"),
        ("d.txt", "delta\n"),
    ] {
        let path = edit.tree.join(name);
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
        let canon = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        let bytes = body.as_bytes();
        edit.seen.returned(
            CallId(1),
            AgentId::MAIN,
            &canon,
            digest(bytes),
            bytes.len(),
            0..bytes.len(),
        );
        edit.seen.recorded(CallId(1));
    }
    let orig_ino = std::fs::metadata(edit.tree.join("a.txt"))
        .map_err(|e| e.to_string())?
        .ino();
    let args = serde_json::json!({
        "changes": [
            {"path": "a.txt", "write": "ALPHA\n"},
            {"path": "b.txt", "delete": true},
            {"path": "c.txt", "move": "c_moved.txt"},
            {"path": "d.txt", "before": "delta", "after": "DELTA"},
        ]
    })
    .to_string();
    let call = write_call(10, "4 files", &args);
    let out = crate::tools::done(&edit, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(edit.undo.copied_bytes(), 0, "hard link uses 0 copy bytes");
    // Verify hard-linked slot keeps the original inode.
    let undo_dir = edit.tree.join(".undo-store");
    let mut found_orig_ino = false;
    for entry in std::fs::read_dir(&undo_dir).map_err(|e| e.to_string())? {
        let meta = entry
            .map_err(|e| e.to_string())?
            .metadata()
            .map_err(|e| e.to_string())?;
        if meta.ino() == orig_ino {
            found_orig_ino = true;
        }
    }
    assert!(
        found_orig_ino,
        "preimage should be hard-linked to original inode"
    );

    // Undo restores all four files (including deleted b.txt and moved c.txt).
    let undone = edit.undo_change(None)?;
    assert!(undone.contains("undid call 10"), "{undone}");
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("a.txt")).map_err(|e| e.to_string())?,
        "alpha\n"
    );
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("b.txt")).map_err(|e| e.to_string())?,
        "beta\n"
    );
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("c.txt")).map_err(|e| e.to_string())?,
        "gamma\n"
    );
    assert!(!edit.tree.join("c_moved.txt").exists());
    assert_eq!(
        std::fs::read_to_string(edit.tree.join("d.txt")).map_err(|e| e.to_string())?,
        "delta\n"
    );
    Ok(())
}

#[test]
fn undo_refused_whole_over_later_write_via_admit_cell() -> Result<(), String> {
    let (_guard, edit) = tool("undo-later-write")?;
    let a = edit.tree.join("a.txt");
    let b = edit.tree.join("b.txt");
    std::fs::write(&a, "one\n").map_err(|e| e.to_string())?;
    std::fs::write(&b, "two\n").map_err(|e| e.to_string())?;
    let args = serde_json::json!({
        "changes": [
            {"path": "a.txt", "before": "one", "after": "ONE"},
            {"path": "b.txt", "before": "two", "after": "TWO"},
        ]
    })
    .to_string();
    let out = crate::tools::done(&edit, &write_call(20, "2 files", &args));
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    // Simulate a later write to b.txt after call 20.
    std::fs::write(&b, "LATER\n").map_err(|e| e.to_string())?;
    let Err(err) = edit.undo_change(None) else {
        return Err("undo over later write must refuse".into());
    };
    assert!(err.contains("b.txt"), "{err}");
    // Whole undo refused: a.txt stays at ONE!
    assert_eq!(
        std::fs::read_to_string(&a).map_err(|e| e.to_string())?,
        "ONE\n"
    );
    assert_eq!(
        std::fs::read_to_string(&b).map_err(|e| e.to_string())?,
        "LATER\n"
    );
    Ok(())
}

#[test]
fn undo_copy_fallback_evicts_oldest_at_cap_and_reports_dropped() -> Result<(), String> {
    let (_guard, tree) = tree("undo-copy-cap")?;
    let store = UndoStore::with_cap_force_copy(tree.join(".undo"), 20);
    let seen = Seen::default();
    let f1 = tree.join("f1.txt");
    let f2 = tree.join("f2.txt");
    std::fs::write(&f1, "1234567890123").map_err(|e| e.to_string())?; // 13 bytes
    std::fs::write(&f2, "abcdefghijklm").map_err(|e| e.to_string())?; // 13 bytes
    let claimed = writfold_harness::claim::Claimed::unchecked(Act::Write);
    let p1 = store.capture_file(&claimed, 1, &f1, digest(b"1234567890123"));
    assert!(matches!(p1, Preimage::Copy { bytes: 13, .. }));
    store.record_edit(
        1,
        AgentId::MAIN,
        vec![crate::tools::edit::undo::UndoCell {
            path: "f1.txt".into(),
            canonical: f1.clone(),
            preimage: p1,
            after_digest: Some(digest(b"new1")),
        }],
    );
    assert_eq!(store.copied_bytes(), 13);
    // Second 13-byte copy exceeds 20-byte cap -> evicts f1's copy!
    let p2 = store.capture_file(&claimed, 2, &f2, digest(b"abcdefghijklm"));
    assert!(matches!(p2, Preimage::Copy { bytes: 13, .. }));
    store.record_edit(
        2,
        AgentId::MAIN,
        vec![crate::tools::edit::undo::UndoCell {
            path: "f2.txt".into(),
            canonical: f2.clone(),
            preimage: p2,
            after_digest: Some(digest(b"new2")),
        }],
    );
    assert_eq!(store.copied_bytes(), 13);
    let Err(err) = store.undo(&claimed, Some(1), None, &seen) else {
        return Err("evicted preimage must refuse".into());
    };
    assert!(err.contains("dropped"), "{err}");
    assert_eq!(COPY_CAP_BYTES, 64 * 1024 * 1024);
    Ok(())
}

#[test]
fn undo_refuses_commands_and_emits() -> Result<(), String> {
    let (_guard, edit) = tool("undo-cmd-emit")?;
    edit.seen
        .record_non_undoable(50, false, "cargo test".into());
    let Err(cmd_err) = edit.undo_change(None) else {
        return Err("command write cannot be undone".into());
    };
    assert!(cmd_err.contains("kept no preimage"), "{cmd_err}");

    edit.seen
        .record_non_undoable(51, true, "origin/main".into());
    let Err(emit_err) = edit.undo_change(None) else {
        return Err("emit cannot be undone".into());
    };
    assert!(emit_err.contains("emit"), "{emit_err}");
    Ok(())
}

#[test]
fn judge_op_gates_edit_performer_on_bound_scope_and_stamp() -> Result<(), String> {
    let (_guard, edit) = tool("judge-op-gate")?;
    let file = edit.tree.join("x.txt");
    std::fs::write(&file, "before\n").map_err(|e| e.to_string())?;
    let call = write_call(100, "x.txt", r#"{"before":"before","after":"after"}"#);

    // 1. Out-of-scope (only Read permit, no Write) -> Refuse, disk untouched!
    let read_only = Allowed::host(vec![Want::tree(Act::Read)]);
    let claims_ro = Claims::new(&call, &read_only, &Unread);
    let out_ro = perform::dispatch(&edit, &call, &claims_ro, true);
    assert_eq!(out_ro.status, Status::Error);
    assert!(out_ro.text.contains("refused"), "{}", out_ro.text);
    assert_eq!(
        std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
        "before\n"
    );

    // 2. Stale verdict stamp -> Rejudge, disk untouched!
    let write_ok = Allowed::host(vec![Want::tree(Act::Write)]);
    let claims_ok = Claims::new(&call, &write_ok, &Unread);
    let out_stale = perform::dispatch(&edit, &call, &claims_ok, false);
    assert_eq!(out_stale.status, Status::Error);
    assert!(out_stale.text.contains("rejudge"), "{}", out_stale.text);
    assert_eq!(
        std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
        "before\n"
    );

    // 3. Out-of-bound (> 64 cells in changes) -> FaultOutOfBound, disk untouched!
    let many_changes: Vec<_> = (0..65)
        .map(|i| serde_json::json!({"path": format!("f{i}.txt"), "create": "x"}))
        .collect();
    let big_call = write_call(
        101,
        "65 files",
        &serde_json::json!({"changes": many_changes}).to_string(),
    );
    let claims_big = Claims::new(&big_call, &write_ok, &Unread);
    let out_oob = perform::dispatch(&edit, &big_call, &claims_big, true);
    assert_eq!(out_oob.status, Status::Error);
    assert!(out_oob.text.contains("fault"), "{}", out_oob.text);
    assert!(!edit.tree.join("f0.txt").exists());

    // 4. Valid scope + within bound + fresh stamp -> Perform(Change)!
    let claims_good = Claims::unchecked(&call, &write_ok, &Unread);
    let out_ok = perform::dispatch(&edit, &call, &claims_good, true);
    assert_eq!(out_ok.status, Status::Ok, "{}", out_ok.text);
    assert_eq!(
        std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
        "after\n"
    );
    Ok(())
}

#[test]
fn stands_after_classifies_partial_cutoff_without_writing() -> Result<(), String> {
    let (_guard, tree) = tree("stands-after-partial")?;
    let f1 = tree.join("one.txt");
    let f2 = tree.join("two.txt");
    std::fs::write(&f1, "NEW1").map_err(|e| e.to_string())?;
    std::fs::write(&f2, "OLD2").map_err(|e| e.to_string())?;
    let open = OpenChange {
        call: CallId(7),
        agent: AgentId::MAIN,
        cells: vec![
            CellDigest {
                path: "one.txt".into(),
                canonical: f1.display().to_string(),
                before: Some(hex(&digest(b"OLD1"))),
                after: Some(hex(&digest(b"NEW1"))),
                whole: true,
            },
            CellDigest {
                path: "two.txt".into(),
                canonical: f2.display().to_string(),
                before: Some(hex(&digest(b"OLD2"))),
                after: Some(hex(&digest(b"NEW2"))),
                whole: true,
            },
        ],
    };
    let (standing, notice, recovered) = recover_after(&open, None);
    assert_eq!(standing, Stands::Some { hold: 1 });
    assert!(
        notice.contains("one.txt") && notice.contains("two.txt"),
        "{notice}"
    );
    assert_eq!(recovered.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&f2).map_err(|e| e.to_string())?,
        "OLD2"
    );
    Ok(())
}
