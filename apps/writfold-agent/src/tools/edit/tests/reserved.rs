//! What no tool writes.
use super::*;
use writfold_harness::tool::Allowed;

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
        let made = edit.run(
            &create_call(id + 10, path, "x"),
            &Allowed::none(),
            &mut |_| {},
        );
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
        let edited = edit.run(&asked, &Allowed::none(), &mut |_| {});
        assert!(
            edited.text.contains("reserved place"),
            "{path}: {}",
            edited.text
        );
    }
    Ok(())
}
