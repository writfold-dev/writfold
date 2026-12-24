//! The edit tool over a real file: refused unread, stale, absent or
//! ambiguous; applied exactly once with nothing else moved; never outside
//! the work tree.
mod rows;

use super::*;
use writfold_harness::tool::Status;
use writfold_harness::{id::AgentId, id::CallId};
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
            trees: Default::default(),
            kb: tree.clone(),
            tree,
            seen: Seen::default(),
        },
    ))
}

fn call(id: u64, before: &str, after: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "src/a.rs".into(),
        args: serde_json::json!({"before": before, "after": after}).to_string(),
    }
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

#[test]
fn an_edit_applies_once_after_a_recorded_read_and_moves_nothing_else() -> TestResult {
    let (_dir, edit) = tool("apply")?;
    let unread = edit.run(&call(2, "z = 9", "z = 10"), &mut |_| {});
    assert_eq!(unread.status, Status::Error);
    assert!(
        unread.text.contains("next: read src/a.rs"),
        "{}",
        unread.text
    );
    read_it(&edit, 1)?;
    let done = edit.run(&call(3, "z = 9", "z = 10"), &mut |_| {});
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 10;\n");
    assert!(done.text.contains("- let z = 9;") || done.text.contains("- z = 9"));
    assert!(done.text.contains("sha256 "));
    // The session knows the bytes it wrote: a second edit needs no new read.
    let again = edit.run(&call(4, "x = 5", "x = 6"), &mut |_| {});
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
    let many = edit.run(&call(2, "= 5;", "= 7;"), &mut |_| {});
    assert!(
        many.text.contains("occurs 2 times") && many.text.contains("lines 1, 2"),
        "{}",
        many.text
    );
    let none = edit.run(&call(3, "w = 1", "w = 2"), &mut |_| {});
    assert!(none.text.contains("occurs 0 times"), "{}", none.text);
    // Another writer changed the file after the read.
    std::fs::write(
        edit.tree.join("src/a.rs"),
        "let x = 5;\nlet y = 5;\nlet z = 8;\n",
    )
    .map_err(|e| e.to_string())?;
    let stale = edit.run(&call(4, "z = 8", "z = 1"), &mut |_| {});
    assert!(stale.text.contains("changed since"), "{}", stale.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 8;\n");
    let mut outside = call(5, "a", "b");
    outside.subject = "../../etc/passwd".into();
    let refused = edit.run(&outside, &mut |_| {});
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
        let refused = edit.run(&asked, &mut |_| {});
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
    let refused = edit.run(&linked, &mut |_| {});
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
        .join(format!("src/.a.rs.writfold-edit-{}", std::process::id()));
    std::os::unix::fs::symlink(&victim, &temp).map_err(|e| e.to_string())?;
    let refused = edit.run(&call(2, "z = 9", "z = 10"), &mut |_| {});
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
    let done = edit.run(
        &call(2, "y = 5;\nlet z = 9", "y = 6;\nlet z = 10"),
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
    let again = edit.run(&call(3, "absent", "x"), &mut |row| {
        refused.push(row.to_owned())
    });
    assert_eq!(again.status, Status::Error);
    assert_eq!(refused, [again.text]);
    Ok(())
}

#[test]
fn several_replacements_apply_together_in_order_or_not_at_all() -> TestResult {
    let (_dir, edit) = tool("batch")?;
    read_it(&edit, 1)?;
    let done = edit.run(
        &batch(
            2,
            serde_json::json!([
                {"before": "x = 5", "after": "x = 6"},
                {"before": "z = 9", "after": "z = 10"},
                // Only exists once the first replacement was made.
                {"before": "x = 6;", "after": "x = 7;"},
            ]),
        ),
        &mut |_| {},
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
    let refused = edit.run(
        &batch(
            3,
            serde_json::json!([
                {"before": "y = 5", "after": "y = 6"},
                {"before": "nowhere", "after": "x"},
            ]),
        ),
        &mut |_| {},
    );
    assert_eq!(refused.status, Status::Error);
    assert!(
        refused.text.contains("edit 2 of 2") && refused.text.contains("nothing was changed"),
        "{}",
        refused.text
    );
    assert_eq!(text(&edit), before);
    // An earlier replacement that makes a later one ambiguous refuses all.
    let refused = edit.run(
        &batch(
            4,
            serde_json::json!([
                {"before": "y = 5", "after": "z = 10"},
                {"before": "z = 10", "after": "z = 0"},
            ]),
        ),
        &mut |_| {},
    );
    assert!(
        refused.text.contains("edit 2 of 2") && refused.text.contains("more than once"),
        "{}",
        refused.text
    );
    assert_eq!(text(&edit), before);
    for bad in [serde_json::json!([]), serde_json::json!([{"before": "x"}])] {
        let refused = edit.run(&batch(5, bad), &mut |_| {});
        assert_eq!(refused.status, Status::Error);
    }
    Ok(())
}

#[test]
fn a_partial_read_licenses_only_the_lines_it_returned() -> TestResult {
    let (_dir, edit) = tool("partial")?;
    read_lines(&edit, 1, 2, 2)?;
    let outside = edit.run(&call(2, "z = 9", "z = 10"), &mut |_| {});
    assert_eq!(outside.status, Status::Error);
    assert!(
        outside
            .text
            .contains("not wholly within lines this session read")
            && outside.text.contains("next: read src/a.rs L3-L3"),
        "{}",
        outside.text
    );
    // The same call touches nothing, and a replacement inside the lines works.
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    let batch_out = edit.run(
        &batch(
            3,
            serde_json::json!([
                {"before": "y = 5", "after": "y = 6"},
                {"before": "z = 9", "after": "z = 10"},
            ]),
        ),
        &mut |_| {},
    );
    assert!(batch_out.text.contains("edit 2 of 2"), "{}", batch_out.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    let inside = edit.run(&call(4, "y = 5", "y = 6"), &mut |_| {});
    assert_eq!(inside.status, Status::Ok, "{}", inside.text);
    // More reads add up; the bytes the edit wrote stay known.
    read_lines(&edit, 5, 3, 3)?;
    let later = edit.run(
        &batch(
            6,
            serde_json::json!([
                {"before": "y = 6", "after": "y = 7"},
                {"before": "z = 9", "after": "z = 10"},
            ]),
        ),
        &mut |_| {},
    );
    assert_eq!(later.status, Status::Ok, "{}", later.text);
    assert_eq!(text(&edit), "let x = 5;\nlet y = 7;\nlet z = 10;\n");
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
    let made = edit.run(
        &create_call(1, "docs/new/note.md", "# note\nbody\n"),
        &mut |_| {},
    );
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
        let again = edit.run(&create_call(2, path, "x"), &mut |_| {});
        assert_eq!(again.status, Status::Error);
        assert!(again.text.contains("never overwrites"), "{}", again.text);
    }
    assert_eq!(text(&edit), "let x = 5;\nlet y = 5;\nlet z = 9;\n");
    // The session wrote it, so it may edit it without a read.
    let mut touch = call(3, "body", "text");
    touch.subject = "docs/new/note.md".into();
    let edited = edit.run(&touch, &mut |_| {});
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
        let refused = edit.run(&create_call(4, path, "x"), &mut |_| {});
        assert_eq!(refused.status, Status::Error, "{path}: {}", refused.text);
    }
    assert!(!std::path::Path::new("/tmp/escape.txt").exists());
    // `create` does not combine with the other forms.
    let mixed = Call {
        args: serde_json::json!({"create": "x", "before": "a", "after": "b"}).to_string(),
        ..create_call(5, "new.txt", "")
    };
    assert_eq!(edit.run(&mixed, &mut |_| {}).status, Status::Error);
    assert!(!edit.tree.join("new.txt").exists());
    Ok(())
}

/// Every kind of reserved place, the KB among them, is refused by an edit
/// and by a create (#1311).
#[test]
fn edit_and_create_refuse_every_reserved_place() -> TestResult {
    let (_dir, mut edit) = tool("every-reserved")?;
    edit.kb = edit.tree.join("records");
    for (at, path) in [
        ".git/config",
        "vendor/lib/.git/config",
        ".writfold/policy.toml",
        "records/note.md",
    ]
    .into_iter()
    .enumerate()
    {
        let id = u64::try_from(at).map_err(|e| e.to_string())?;
        let made = edit.run(&create_call(id + 10, path, "x"), &mut |_| {});
        assert!(
            made.text.contains("reserved place"),
            "{path}: {}",
            made.text
        );
        assert!(!edit.tree.join(path).exists(), "{path} was made");
        let file = edit.tree.join(path);
        let dir = file.parent().ok_or("no parent")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(&file, "old").map_err(|e| e.to_string())?;
        let mut asked = call(id + 20, "old", "new");
        asked.subject = path.into();
        let edited = edit.run(&asked, &mut |_| {});
        assert!(
            edited.text.contains("reserved place"),
            "{path}: {}",
            edited.text
        );
    }
    Ok(())
}
