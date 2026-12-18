//! The edit tool over a real file: refused unread, stale, absent or
//! ambiguous; applied exactly once with nothing else moved; never outside
//! the work tree.
use super::*;
use writfold_harness::{id::AgentId, id::CallId};

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<PathBuf, String> {
    let at = std::env::temp_dir().join(format!("writfold-edit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(at.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(at.join("src/a.rs"), "let x = 5;\nlet y = 5;\nlet z = 9;\n")
        .map_err(|e| e.to_string())?;
    std::fs::canonicalize(&at).map_err(|e| e.to_string())
}

fn call(id: u64, before: &str, after: &str) -> Call {
    Call {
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
    edit.seen.returned(CallId(id), &file, digest(&bytes));
    edit.seen.recorded(CallId(id));
    Ok(())
}

fn text(edit: &Edit) -> String {
    std::fs::read_to_string(edit.tree.join("src/a.rs")).unwrap_or_default()
}

#[test]
fn an_edit_applies_once_after_a_recorded_read_and_moves_nothing_else() -> TestResult {
    let edit = Edit {
        tree: tree("apply")?,
        seen: Seen::default(),
    };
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
    let edit = Edit {
        tree: tree("refuse")?,
        seen: Seen::default(),
    };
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
