//! #1584 tests: per-agent views, another writer vs own command, resume/rewind/
//! unreadable lost views, write-tool inventory, and single caller of `current`.
use super::*;
use crate::seen::{LostWhy, stat_of};
use writfold_harness::id::AgentId;

fn edit_as(id: u64, agent: AgentId, before: &str, after: &str) -> Call {
    Call {
        agent,
        ..call(id, before, after)
    }
}

#[test]
fn another_writer_and_sibling_refuse_and_read_mends_both_orders() -> TestResult {
    let (_dir, edit) = tool("writers-1584")?;
    read_it(&edit, 1)?;
    // Another writer changes the file after agent's read -> refused naming read.
    std::fs::write(
        edit.tree.join("src/a.rs"),
        "let x = 5;\nlet y = 5;\nlet z = 9;\n// ext\n",
    )
    .map_err(|e| e.to_string())?;
    let stale = crate::tools::done(&edit, &call(2, "z = 9", "z = 10"));
    assert_eq!(stale.status, Status::Error, "{}", stale.text);
    assert_eq!(
        stale.text,
        "refused: src/a.rs changed since you last read or wrote it, and not by a call of yours; nothing was changed; next: read src/a.rs"
    );
    // After a read, the same edit applies.
    read_it(&edit, 3)?;
    let ok = crate::tools::done(&edit, &call(4, "z = 9", "z = 10"));
    assert_eq!(ok.status, Status::Ok, "{}", ok.text);

    // Opposite order: another writer writes first, then agent reads, then edits -> applies.
    std::fs::write(
        edit.tree.join("src/a.rs"),
        "let x = 5;\nlet y = 5;\nlet z = 11;\n",
    )
    .map_err(|e| e.to_string())?;
    read_it(&edit, 5)?;
    let ok2 = crate::tools::done(&edit, &call(6, "z = 11", "z = 12"));
    assert_eq!(ok2.status, Status::Ok, "{}", ok2.text);

    // Sibling agent edits the file -> main agent's view is stale; after read, applies.
    let sibling = AgentId(2);
    let sib_edit = crate::tools::done(&edit, &edit_as(7, sibling, "x = 5", "x = 8"));
    assert_eq!(sib_edit.status, Status::Ok, "{}", sib_edit.text);
    let main_stale = crate::tools::done(&edit, &call(8, "y = 5", "y = 6"));
    assert_eq!(main_stale.status, Status::Error, "{}", main_stale.text);
    assert!(
        main_stale.text.contains("next: read src/a.rs"),
        "{}",
        main_stale.text
    );
    read_it(&edit, 9)?;
    let main_ok = crate::tools::done(&edit, &call(10, "y = 5", "y = 6"));
    assert_eq!(main_ok.status, Status::Ok, "{}", main_ok.text);
    Ok(())
}

#[test]
fn resume_rewind_and_poisoned_record_refuse_as_lost_never_none() -> TestResult {
    let (_dir, edit) = tool("lost-1584")?;
    let untouched = edit.tree.join("src/other.rs");
    std::fs::write(&untouched, "let a = 1;\n").map_err(|e| e.to_string())?;

    // Resume marks every file lost for every agent, including untouched files.
    edit.seen.resumed(&[AgentId::MAIN]);
    let mut touch_other = call(1, "a = 1", "a = 2");
    touch_other.subject = "src/other.rs".into();
    let resumed = crate::tools::done(&edit, &touch_other);
    assert_eq!(resumed.status, Status::Error, "{}", resumed.text);
    assert_eq!(
        resumed.text,
        "refused: this session was closed and opened again, and what you had of src/other.rs is not known; nothing was changed; next: read src/other.rs"
    );

    // Rewind marks only the rewound agent lost; sibling keeps its view.
    let (_d2, edit2) = tool("rewind-1584")?;
    read_it(&edit2, 1)?;
    edit2.seen.rewound(AgentId::MAIN);
    let rewound = crate::tools::done(&edit2, &call(2, "z = 9", "z = 10"));
    assert_eq!(rewound.status, Status::Error, "{}", rewound.text);
    assert_eq!(
        rewound.text,
        "refused: the conversation was taken back, and what you have of src/a.rs may be older than the file; nothing was changed; next: read src/a.rs"
    );
    let sibling_ok = crate::tools::done(&edit2, &edit_as(3, AgentId(2), "z = 9", "z = 10"));
    assert_eq!(sibling_ok.status, Status::Ok, "{}", sibling_ok.text);

    // Unreadable/poisoned record returns Lost, never None.
    let (_d3, edit3) = tool("poison-1584")?;
    edit3.seen.poison_for_test();
    let poisoned = crate::tools::done(&edit3, &call(4, "z = 9", "z = 10"));
    assert_eq!(poisoned.status, Status::Error, "{}", poisoned.text);
    assert_eq!(
        poisoned.text,
        "refused: the session's record of src/a.rs cannot be read; nothing was changed; next: read src/a.rs"
    );
    Ok(())
}

#[test]
fn command_renewal_never_mends_lost_or_stale_and_moved_while_hashing_is_lost() -> TestResult {
    let (_dir, edit) = tool("cmd-renew-1584")?;
    let file = std::fs::canonicalize(edit.tree.join("src/a.rs")).map_err(|e| e.to_string())?;
    let new_bytes = b"let x = 5;\nlet y = 5;\nlet z = 99;\n";

    // After resume (Lost), a command changing the file does NOT renew the view.
    edit.seen.resumed(&[AgentId::MAIN]);
    let b_stat = stat_of(&file);
    std::fs::write(&file, new_bytes).map_err(|e| e.to_string())?;
    let a_stat = stat_of(&file);
    edit.seen.renew_by_command(
        AgentId::MAIN,
        &file,
        b_stat,
        Some(digest(new_bytes)),
        a_stat,
        false,
    );
    let after_resume = crate::tools::done(&edit, &call(1, "z = 99", "z = 100"));
    assert_eq!(after_resume.status, Status::Error, "{}", after_resume.text);
    assert!(
        after_resume.text.contains("closed and opened again"),
        "{}",
        after_resume.text
    );

    // Stale view (another writer changed file before command ran): command does NOT renew.
    let (_d2, edit2) = tool("cmd-stale-1584")?;
    let file2 = std::fs::canonicalize(edit2.tree.join("src/a.rs")).map_err(|e| e.to_string())?;
    read_it(&edit2, 1)?;
    std::fs::write(&file2, b"let x = 5;\nlet y = 5;\nlet z = 77;\n// ext\n")
        .map_err(|e| e.to_string())?;
    let ext_stat = stat_of(&file2);
    std::fs::write(&file2, new_bytes).map_err(|e| e.to_string())?;
    let cmd_stat = stat_of(&file2);
    edit2.seen.renew_by_command(
        AgentId::MAIN,
        &file2,
        ext_stat,
        Some(digest(new_bytes)),
        cmd_stat,
        false,
    );
    let after_stale = crate::tools::done(&edit2, &call(2, "z = 99", "z = 100"));
    assert_eq!(after_stale.status, Status::Error, "{}", after_stale.text);
    assert!(
        after_stale.text.contains("next: read src/a.rs"),
        "{}",
        after_stale.text
    );

    // Moved while hashing -> Lost, NOT renewed.
    let (_d3, edit3) = tool("cmd-moved-1584")?;
    let file3 = std::fs::canonicalize(edit3.tree.join("src/a.rs")).map_err(|e| e.to_string())?;
    let b3 = stat_of(&file3);
    std::fs::write(&file3, new_bytes).map_err(|e| e.to_string())?;
    edit3
        .seen
        .renew_by_command(AgentId::MAIN, &file3, b3, None, stat_of(&file3), true);
    assert_eq!(
        edit3.seen.view(AgentId::MAIN, &file3),
        crate::seen::AgentView::Lost(LostWhy::Unreadable)
    );
    let after_moved = crate::tools::done(&edit3, &call(3, "z = 99", "z = 100"));
    assert_eq!(after_moved.status, Status::Error, "{}", after_moved.text);
    Ok(())
}

#[test]
fn splice_current_has_one_production_caller() -> TestResult {
    // Verify `splice::current` has only one production caller (`apply_all`).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .ok_or("workspace root")?;
    let batch =
        std::fs::read_to_string(root.join("crates/writfold-core/src/native/splice/batch.rs"))
            .map_err(|e| e.to_string())?;
    assert!(batch.contains("current("));
    let splice = std::fs::read_to_string(root.join("crates/writfold-core/src/native/splice.rs"))
        .map_err(|e| e.to_string())?;
    assert!(splice.contains("pub fn current("));
    // Ensure no caller outside `writfold-core::native::splice::batch` calls `splice::current`.
    for dir in ["apps/writfold-agent/src", "crates/writfold-harness/src"] {
        let mut stack = vec![root.join(dir)];
        while let Some(at) = stack.pop() {
            for entry in std::fs::read_dir(&at).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let src = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let needle = concat!("splice", "::current(");
                    assert!(
                        !src.contains(needle),
                        "unexpected caller of splice::current in {}",
                        path.display()
                    );
                }
            }
        }
    }
    Ok(())
}
