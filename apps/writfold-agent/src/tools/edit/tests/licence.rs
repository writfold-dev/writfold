//! What a partial read licenses, and a create.
use super::*;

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
