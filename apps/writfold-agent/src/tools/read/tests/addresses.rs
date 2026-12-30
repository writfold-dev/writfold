//! `read` addresses (#1743): `git:REV:PATH`, `kb:ID`, `task:N` beside `agent:N`,
//! and refusal of unknown schemes naming all known ones.
use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn read_tool(tree: &Path, kb: &Path) -> Read {
    Read {
        work: Default::default(),
        trees: Default::default(),
        tree: tree.to_path_buf(),
        kb: kb.to_path_buf(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
        pictures: Default::default(),
    }
}

#[test]
fn git_address_reads_blob_and_folder_with_one_git_start_and_no_view() -> Result<(), String> {
    let (_guard, tree, git) = pinned_fixture("git-addr")?;
    std::fs::write(tree.join("a.rs"), "v2-line1\nv2-line2\n").map_err(|e| e.to_string())?;
    git(&["commit", "-q", "-am", "two"])?;
    // Delete from the work tree: reading `HEAD~1` still succeeds without touching the work tree.
    std::fs::remove_file(tree.join("a.rs")).map_err(|e| e.to_string())?;

    let read = read_tool(&tree, &tree);
    let before_starts = read.pins.git_starts();
    let out = crate::tools::done(&read, &call("git:HEAD~1:a.rs", ""));
    let after_starts = read.pins.git_starts();
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.text, "1│a\n");
    assert_eq!(out.receipt.source.as_deref(), Some("git:HEAD~1:a.rs#L1-L1"));
    assert_eq!(out.receipt.coverage, Coverage::Whole);
    assert_eq!(
        after_starts - before_starts,
        1,
        "blob read must start Git once"
    );
    assert_eq!(read.pins.asked(), 0, "git address must not pin work tree");

    // Folder listing at revision (`src/` and root `/`).
    let before_dir = read.pins.git_starts();
    let dir_out = crate::tools::done(&read, &call("git:HEAD:src/", ""));
    let after_dir = read.pins.git_starts();
    assert_eq!(dir_out.status, Status::Ok, "{}", dir_out.text);
    assert_eq!(dir_out.text, "1│b.rs\n");
    assert_eq!(after_dir - before_dir, 1, "folder read must start Git once");

    let root_out = crate::tools::done(&read, &call("git:HEAD:/", "plain"));
    assert_eq!(root_out.status, Status::Ok, "{}", root_out.text);
    assert!(root_out.text.contains("a.rs\n"), "{}", root_out.text);
    assert!(root_out.text.contains("src/\n"), "{}", root_out.text);

    // Reading at a revision gives NO view of the work-tree file for `edit`.
    std::fs::write(tree.join("a.rs"), "a\n").map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(tree.join("a.rs")).map_err(|e| e.to_string())?;
    let read_call = call("git:HEAD~1:a.rs", "");
    let _ = crate::tools::done(&read, &read_call);
    read.seen.recorded(read_call.id);
    assert!(
        read.seen.read(AgentId::MAIN, &canon).is_none(),
        "git:REV:PATH must never populate Seen for edit"
    );
    Ok(())
}

#[test]
fn git_address_keeps_hooks_and_filters_inert() -> Result<(), String> {
    let (_guard, tree, git) = pinned_fixture("git-inert")?;
    let mark = tree.with_file_name("ran-hook-or-filter");
    let script = tree.join("trap.sh");
    std::fs::write(
        &script,
        format!("#!/bin/sh\n/usr/bin/touch '{}'\n/bin/cat\n", mark.display()),
    )
    .map_err(|e| e.to_string())?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    git(&["config", "filter.x.smudge", "./trap.sh"])?;
    git(&["config", "filter.x.clean", "./trap.sh"])?;
    std::fs::write(tree.join(".gitattributes"), "a.rs filter=x\n").map_err(|e| e.to_string())?;
    let read = read_tool(&tree, &tree);
    let out = crate::tools::done(&read, &call("git:HEAD:a.rs", ""));
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.text, "1│a\n");
    assert!(
        !mark.exists(),
        "filter or hook ran during read git:HEAD:a.rs"
    );
    Ok(())
}

#[test]
fn kb_address_reads_record_like_kb_context_and_refuses_missing_id() -> Result<(), String> {
    let (_guard, tree) = dir("kb-addr")?;
    let assets = tree.join("inventory/assets");
    std::fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
    std::fs::write(
        assets.join("harbor-api.json"),
        r#"{"id":"harbor-api","kind":"service","name":"Harbor billing API","owner":"team-quay","owner_source":"fixture","lifecycle":"active","projects":["harbor"],"schema_version":1,"verified_at":"2026-01-05","ttl":"30d"}"#,
    )
    .map_err(|e| e.to_string())?;
    let status = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&tree)
        .args(["init", "-q"])
        .status()
        .map_err(|e| e.to_string())?;
    assert!(status.success(), "git init failed");
    let read = read_tool(&tree, &tree);
    let out = crate::tools::done(&read, &call("kb:harbor-api", "plain"));
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(out.text.contains("harbor-api"), "{}", out.text);
    assert!(
        out.receipt
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("kb:harbor-api#L1-L")),
        "{:?}",
        out.receipt.source
    );

    let missing = crate::tools::done(&read, &call("kb:no-such-record-xyz", ""));
    assert_eq!(missing.status, Status::Error, "{}", missing.text);
    assert!(
        missing.text.contains("kb:no-such-record-xyz"),
        "{}",
        missing.text
    );
    Ok(())
}

#[test]
fn task_address_and_unknown_scheme_work_through_single_resolver() -> Result<(), String> {
    let (_guard, tree) = dir("task-unknown")?;
    let read = read_tool(&tree, &tree);
    let mut cmd = std::process::Command::new("sh");
    cmd.args(["-c", "echo task-line-one; echo task-line-two"]);
    let id = read.retained.tasks.spawn(
        AgentId::MAIN,
        cmd,
        ("echo".into(), "test".into()),
        (false, true, 1),
    )?;
    let _ = read
        .retained
        .tasks
        .wait(id, true, std::time::Duration::from_secs(5))?;
    let out = crate::tools::done(&read, &call(&format!("task:{id}"), ""));
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(out.text.contains("task-line-one"), "{}", out.text);
    assert!(out.text.contains("task-line-two"), "{}", out.text);

    let bad = crate::tools::done(&read, &call("unknown:thing", ""));
    assert_eq!(bad.status, Status::Error);
    assert!(bad.text.contains("unknown read address"), "{}", bad.text);
    assert!(bad.text.contains("git:<rev>:<path>"), "{}", bad.text);
    assert!(bad.text.contains("kb:<id>"), "{}", bad.text);
    Ok(())
}
