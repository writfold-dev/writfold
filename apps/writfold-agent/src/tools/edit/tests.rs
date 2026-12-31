//! The edit tool over a real file: refused unread, stale, absent or ambiguous;
//! applied exactly once with nothing else moved; never outside the work tree.
mod rows;
mod undo_1739;

use super::*;
use rows::call;
use writfold_harness::tool::Allowed;
use writfold_harness::{id::AgentId, id::CallId, tool::Status};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<(Dir, PathBuf), String> {
    let at = Dir::new(&format!("edit-{name}")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(at.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(at.join("src/a.rs"), "let x = 5;\nlet y = 5;\nlet z = 9;\n")
        .map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

fn tool(name: &str) -> Result<(Dir, Edit), String> {
    let (guard, tree) = tree(name)?;
    Ok((
        guard,
        Edit {
            work: Default::default(),
            trees: Default::default(),
            kb: tree.clone(),
            undo: super::undo::UndoStore::with_cap(
                tree.join(".undo-store"),
                super::undo::COPY_CAP_BYTES,
            ),
            tree,
            seen: Seen::default(),
        },
    ))
}

/// The session read and recorded `src/a.rs` as it is now.
fn read_it(edit: &Edit, id: u64) -> TestResult {
    let file = edit.tree.join("src/a.rs");
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    edit.seen.returned(
        CallId(id),
        AgentId::MAIN,
        &file,
        digest(&bytes),
        bytes.len(),
        0..bytes.len(),
    );
    edit.seen.recorded(CallId(id));
    Ok(())
}

/// The session read only the bytes `lines` of `src/a.rs` (1-based, inclusive).
fn read_lines(edit: &Edit, id: u64, first: usize, last: usize) -> TestResult {
    let file = edit.tree.join("src/a.rs");
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            bytes
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(at, _)| at + 1),
        )
        .collect();
    let (begin, end) = (starts[first - 1], starts[last]);
    edit.seen.returned(
        CallId(id),
        AgentId::MAIN,
        &file,
        digest(&bytes),
        bytes.len(),
        begin..end,
    );
    edit.seen.recorded(CallId(id));
    Ok(())
}

fn batch(id: u64, edits: serde_json::Value) -> Call {
    Call {
        args: serde_json::json!({ "edits": edits }).to_string(),
        ..call(id, "", "")
    }
}

fn text(edit: &Edit) -> String {
    std::fs::read_to_string(edit.tree.join("src/a.rs")).unwrap_or_default()
}

mod change_1736;
mod reserved;
mod views_1584;

#[test]
fn an_edit_applies_once_without_prior_read_and_moves_nothing_else() -> TestResult {
    let (_dir, edit) = tool("apply")?;
    // #1584: with no view, a unique named replacement applies directly.
    let first = crate::tools::done(&edit, &call(2, "z = 9", "z = 10"));
    assert_eq!(first.status, Status::Ok, "{}", first.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 10;\n");
    assert!(first.text.contains("- let z = 9;") || first.text.contains("- z = 9"));
    assert!(first.text.contains("sha256 "));
    // The session knows the bytes it wrote: a second edit needs no new read.
    let again = crate::tools::done(&edit, &call(4, "x = 5", "x = 6"));
    assert_eq!(again.status, Status::Ok, "{}", again.text);
    assert_eq!(text(&edit), "let x = 6;\nlet y = 5;\nlet z = 10;\n");
    let leftovers = std::fs::read_dir(edit.tree.join("src"))
        .map_err(|e| e.to_string())?
        .count();
    assert_eq!(leftovers, 1, "a temporary file was left behind");
    Ok(())
}

#[test]
fn a_changed_file_an_absent_or_ambiguous_before_and_a_path_outside_are_refused() -> TestResult {
    let (_dir, edit) = tool("refuse")?;
    read_it(&edit, 1)?;
    let many = crate::tools::done(&edit, &call(2, "= 5;", "= 7;"));
    assert!(
        many.text.contains("occurs 2 times") && many.text.contains("lines 1, 2"),
        "{}",
        many.text
    );
    let none = crate::tools::done(&edit, &call(3, "w = 1", "w = 2"));
    assert!(none.text.contains("occurs 0 times"), "{}", none.text);
    // Another writer changed the file after the read.
    std::fs::write(
        edit.tree.join("src/a.rs"),
        "let x = 5;\nlet y = 5;\nlet z = 8;\n",
    )
    .map_err(|e| e.to_string())?;
    let stale = crate::tools::done(&edit, &call(4, "z = 8", "z = 1"));
    assert!(stale.text.contains("changed since"), "{}", stale.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 8;\n");
    let mut outside = call(5, "a", "b");
    outside.subject = "../../etc/passwd".into();
    let refused = crate::tools::done(&edit, &outside);
    assert_eq!(refused.status, Status::Error);
    assert!(
        refused.text.contains("not a file in the work tree") || refused.text.contains("No such"),
        "{}",
        refused.text
    );
    Ok(())
}

#[test]
fn a_reserved_place_is_never_edited_even_after_a_recorded_read() -> TestResult {
    let (_dir, edit) = tool("reserved")?;
    for (path, text) in [
        (".git/config", "[core]\n\tbare = false\n"),
        (".writfold/guards/rule.toml", "action = \"block\"\n"),
        ("vendor/lib/.git/config", "[core]\n\tbare = false\n"),
    ] {
        let file = edit.tree.join(path);
        let dir = file.parent().ok_or("no parent")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        edit.seen.returned(
            CallId(1),
            AgentId::MAIN,
            &file,
            digest(text.as_bytes()),
            text.len(),
            0..text.len(),
        );
        edit.seen.recorded(CallId(1));
        let mut asked = call(2, "false", "true");
        asked.subject = path.into();
        if path.starts_with(".writfold") {
            asked = Call {
                args: serde_json::json!({"before": "block", "after": "audit"}).to_string(),
                ..asked
            };
        }
        let refused = crate::tools::done(&edit, &asked);
        assert_eq!(refused.status, Status::Error, "{path}");
        assert!(refused.text.contains("reserved place"), "{}", refused.text);
        let now = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        assert_eq!(now, text, "{path} was written");
    }
    // A link in the tree to a reserved file is the reserved file.
    std::os::unix::fs::symlink(edit.tree.join(".git/config"), edit.tree.join("src/link"))
        .map_err(|e| e.to_string())?;
    let mut linked = call(3, "false", "true");
    linked.subject = "src/link".into();
    let refused = crate::tools::done(&edit, &linked);
    assert!(refused.text.contains("reserved place"), "{}", refused.text);
    Ok(())
}

#[test]
fn a_planted_temporary_name_is_never_followed() -> TestResult {
    let (_dir, edit) = tool("planted")?;
    read_it(&edit, 1)?;
    let victim = edit.tree.join("victim");
    std::fs::write(&victim, "keep\n").map_err(|e| e.to_string())?;
    let temp = edit
        .tree
        .join(format!("src/.a.rs.writfold-edit-{}-2", std::process::id()));
    std::os::unix::fs::symlink(&victim, &temp).map_err(|e| e.to_string())?;
    let refused = crate::tools::done(&edit, &call(2, "z = 9", "z = 10"));
    assert_eq!(refused.status, Status::Error, "{}", refused.text);
    let kept = std::fs::read_to_string(&victim).map_err(|e| e.to_string())?;
    assert_eq!(kept, "keep\n");
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    Ok(())
}

#[test]
fn the_operator_is_shown_each_replaced_row_with_its_line_number() -> TestResult {
    let (_dir, edit) = tool("rows")?;
    read_it(&edit, 1)?;
    let mut shown = Vec::new();
    let done = crate::tools::tried(
        &edit,
        &call(2, "y = 5;\nlet z = 9", "y = 6;\nlet z = 10"),
        &Allowed::host(Vec::new()),
        &mut |row| {
            shown.push(row.to_owned());
        },
    );
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert_eq!(
        shown,
        [
            "2 - y = 5;",
            "3 - let z = 9",
            "2 + y = 6;",
            "3 + let z = 10"
        ]
    );
    let mut refused = Vec::new();
    let again = crate::tools::tried(
        &edit,
        &call(3, "absent", "x"),
        &Allowed::host(Vec::new()),
        &mut |row| refused.push(row.to_owned()),
    );
    assert_eq!(again.status, Status::Error);
    assert_eq!(refused, [again.text]);
    Ok(())
}

#[test]
fn several_replacements_apply_together_in_order_or_not_at_all() -> TestResult {
    let (_dir, edit) = tool("batch")?;
    read_it(&edit, 1)?;
    let done = crate::tools::done(
        &edit,
        &batch(
            2,
            serde_json::json!([
                {"before": "x = 5", "after": "x = 6"},
                {"before": "z = 9", "after": "z = 10"},
                // Only exists once the first replacement was made.
                {"before": "x = 6;", "after": "x = 7;"},
            ]),
        ),
    );
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert_eq!(text(&edit), "let x = 7;\nlet y = 5;\nlet z = 10;\n");
    assert!(
        done.text
            .contains("edited 3 places in src/a.rs, all applied"),
        "{}",
        done.text
    );
    assert!(done.text.contains("edit 3 at line 1"), "{}", done.text);
    let leftovers = std::fs::read_dir(edit.tree.join("src"))
        .map_err(|e| e.to_string())?
        .count();
    assert_eq!(leftovers, 1, "a temporary file was left behind");
    // One that does not apply leaves the file as it was, and says which.
    let before = text(&edit);
    let refused = crate::tools::done(
        &edit,
        &batch(
            3,
            serde_json::json!([
                {"before": "y = 5", "after": "y = 6"},
                {"before": "nowhere", "after": "x"},
            ]),
        ),
    );
    assert_eq!(refused.status, Status::Error);
    assert!(
        refused.text.contains("edit 2 of 2") && refused.text.contains("nothing was changed"),
        "{}",
        refused.text
    );
    assert_eq!(text(&edit), before);
    // An earlier replacement that makes a later one ambiguous refuses all.
    let refused = crate::tools::done(
        &edit,
        &batch(
            4,
            serde_json::json!([
                {"before": "y = 5", "after": "z = 10"},
                {"before": "z = 10", "after": "z = 0"},
            ]),
        ),
    );
    assert!(
        refused.text.contains("edit 2 of 2") && refused.text.contains("more than once"),
        "{}",
        refused.text
    );
    assert_eq!(text(&edit), before);
    for bad in [serde_json::json!([]), serde_json::json!([{"before": "x"}])] {
        let refused = crate::tools::done(&edit, &batch(5, bad));
        assert_eq!(refused.status, Status::Error);
    }
    Ok(())
}

#[test]
fn a_partial_read_allows_named_edit_but_refuses_whole_write_or_delete() -> TestResult {
    let (_dir, edit) = tool("partial")?;
    read_lines(&edit, 1, 2, 2)?;
    // #1736: whole-file write and delete refuse without a whole view.
    let whole_write = Call {
        args: serde_json::json!({"write": "replaced\n"}).to_string(),
        ..call(2, "", "")
    };
    let refused_write = crate::tools::done(&edit, &whole_write);
    assert_eq!(
        refused_write.status,
        Status::Error,
        "{}",
        refused_write.text
    );
    assert!(
        refused_write.text.contains("read src/a.rs"),
        "{}",
        refused_write.text
    );
    let whole_delete = Call {
        args: serde_json::json!({"delete": true}).to_string(),
        ..call(3, "", "")
    };
    let refused_delete = crate::tools::done(&edit, &whole_delete);
    assert_eq!(
        refused_delete.status,
        Status::Error,
        "{}",
        refused_delete.text
    );
    assert!(
        refused_delete.text.contains("read src/a.rs"),
        "{}",
        refused_delete.text
    );
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    // #1584: a named before/after edit applies anywhere on an unchanged file.
    let named = crate::tools::done(&edit, &call(4, "z = 9", "z = 10"));
    assert_eq!(named.status, Status::Ok, "{}", named.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 10;\n");
    // After a whole read, whole-file write applies.
    read_it(&edit, 5)?;
    let applied = crate::tools::done(&edit, &whole_write);
    assert_eq!(applied.status, Status::Ok, "{}", applied.text);
    assert_eq!(text(&edit), "replaced\n");
    Ok(())
}

fn create_call(id: u64, path: &str, text: &str) -> Call {
    Call {
        subject: path.into(),
        args: serde_json::json!({ "create": text }).to_string(),
        ..call(id, "", "")
    }
}

#[test]
fn a_create_makes_the_file_whole_and_never_overwrites_or_leaves_the_tree() -> TestResult {
    let (_dir, edit) = tool("create")?;
    let made = crate::tools::done(&edit, &create_call(1, "docs/new/note.md", "# note\nbody\n"));
    assert_eq!(made.status, Status::Ok, "{}", made.text);
    let at = edit.tree.join("docs/new/note.md");
    assert_eq!(
        std::fs::read_to_string(&at).map_err(|e| e.to_string())?,
        "# note\nbody\n"
    );
    let said = "created: 2 lines in docs/new/note.md (12 bytes)";
    assert!(made.text.contains(said), "{}", made.text);
    let names: Vec<_> = std::fs::read_dir(edit.tree.join("docs/new"))
        .map_err(|e| e.to_string())?
        .collect();
    assert_eq!(names.len(), 1, "a temporary file was left behind");
    // Never over a file, even an empty one or one the session never read.
    for path in ["docs/new/note.md", "src/a.rs"] {
        let again = crate::tools::done(&edit, &create_call(2, path, "x"));
        assert_eq!(again.status, Status::Error);
        assert!(again.text.contains("never overwrites"), "{}", again.text);
    }
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    // The session wrote it, so it may edit it without a read.
    let mut touch = call(3, "body", "text");
    touch.subject = "docs/new/note.md".into();
    let edited = crate::tools::done(&edit, &touch);
    assert_eq!(edited.status, Status::Ok, "{}", edited.text);
    // Out of the tree, through a link, or into a reserved place: refused.
    std::os::unix::fs::symlink("/tmp", edit.tree.join("out")).map_err(|e| e.to_string())?;
    for path in [
        "../escape.txt",
        "/tmp/escape.txt",
        "out/escape.txt",
        ".git/hook",
        ".writfold/x.toml",
        "a/../../b",
    ] {
        let refused = crate::tools::done(&edit, &create_call(4, path, "x"));
        assert_eq!(refused.status, Status::Error, "{path}: {}", refused.text);
    }
    assert!(!std::path::Path::new("/tmp/escape.txt").exists());
    // `create` does not combine with the other forms.
    let mixed = Call {
        args: serde_json::json!({"create": "x", "before": "a", "after": "b"}).to_string(),
        ..create_call(5, "new.txt", "")
    };
    assert_eq!(crate::tools::done(&edit, &mixed).status, Status::Error);
    assert!(!edit.tree.join("new.txt").exists());
    Ok(())
}
