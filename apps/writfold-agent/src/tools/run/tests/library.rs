//! A program that loads from beside its folder (#1062), on a made-up home.
use super::*;
use crate::roots::{Roots, Shared};
use std::os::unix::fs::PermissionsExt;

/// A made-up home with `PREFIX/bin/NAME`, a script that reads `PREFIX/lib`
/// and says what the loader says when it cannot.
fn made(name: &str) -> Result<(writfold_runtime::testdir::Dir, PathBuf, PathBuf), String> {
    let dir = writfold_runtime::testdir::Dir::new(name).map_err(|e| e.to_string())?;
    let home = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let prefix = home.join("store/pkg");
    for part in ["bin", "lib"] {
        std::fs::create_dir_all(prefix.join(part)).map_err(|e| e.to_string())?;
    }
    let file = prefix.join("bin/frob");
    let script = format!(
        "#!/bin/sh\ncat {0}/lib/part 2>/dev/null && exit 0\necho 'frob: error while loading shared libraries: libfrob.so: cannot open shared object file: No such file or directory' >&2\nexit 127\n",
        prefix.display()
    );
    std::fs::write(&file, script).map_err(|e| e.to_string())?;
    std::fs::write(prefix.join("lib/part"), "loaded\n").map_err(|e| e.to_string())?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    Ok((dir, home, prefix))
}

#[test]
fn a_library_that_is_not_shown_is_named_asked_for_and_then_loaded() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let (_dir, home, prefix) = made("run-library")?;
    let run = tool("library")?;
    // As after a yes given before the lib was looked for: `bin` alone.
    let roots = Roots {
        bind: vec![prefix.join("bin")],
        path: vec![prefix.join("bin")],
        ..Roots::default()
    };
    run.roots.open(roots, Some(home), &run.tree);
    run.roots.present(true);
    let failed = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    let lib = prefix.join("lib").display().to_string();
    for part in ["could not load libfrob.so", "the operator is being asked"] {
        assert!(failed.text.contains(part), "{}", failed.text);
    }
    assert!(
        !failed.text.contains("did not find a program"),
        "{}",
        failed.text
    );
    let question = run.roots.ask_about(CallId(1)).ok_or("asked")?;
    assert!(
        question.text.contains("loads from ~/store/pkg/lib"),
        "{}",
        question.text
    );
    run.roots.answer(&question.text, "Yes");
    assert!(
        run.roots
            .now()
            .bind
            .iter()
            .any(|f| f.display().to_string() == lib)
    );
    let ran = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    assert!(ran.text.contains("loaded"), "{}", ran.text);
    Ok(())
}

#[test]
fn a_loader_line_for_no_program_of_home_asks_nothing() {
    let shared = Shared::default();
    let text =
        "x\n/usr/bin/nothing-here: error while loading shared libraries: liby.so: cannot open";
    let found = barred::unloaded(text);
    assert_eq!(found, Some(("nothing-here", "liby.so")));
    let note = found.map(|found| barred::library(CallId(1), found, &shared));
    assert_eq!(note.as_deref(), Some(""));
    assert!(shared.ask_about(CallId(1)).is_none());
}
