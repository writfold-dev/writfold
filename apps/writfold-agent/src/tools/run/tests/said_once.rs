//! The lines that are the same from result to result are read once, and
//! Git's own files are counted (#1583).
use super::*;
use writfold_core::native::approval::Mode;
use writfold_harness::did::Did;

const OUTSIDE: &str = "outside the work tree: it ran outside the sandbox";
const IGNORED: &str = "not observed: dist/ (ignored by Git)";

#[test]
fn the_constant_lines_are_said_once_until_the_mode_or_the_context_changes() -> TestResult {
    let run = tool("once")?;
    std::fs::write(run.tree.join(".gitignore"), "dist/\n").map_err(|e| e.to_string())?;
    std::fs::create_dir_all(run.tree.join("dist")).map_err(|e| e.to_string())?;
    let said = || {
        let asked = call(
            "true",
            serde_json::json!({"outside": true, "why": "a look"}),
        );
        run.approve(&asked);
        let done = run.run_given(&asked, &mut |_| {});
        // The receipt holds it every time.
        assert!(done.did.contains(&Did::Unobserved), "{done:?}");
        let lines = [OUTSIDE, IGNORED].map(|line| done.text.contains(line));
        assert_eq!(lines[0], lines[1], "{}", done.text);
        lines[0]
    };
    assert_eq!([said(), said(), said()], [true, false, false]);
    run.known.once.follow(Mode::Open);
    assert_eq!([said(), said()], [true, false]);
    run.known.once.follow(Mode::Open);
    assert!(!said(), "the same mode again");
    run.known.once.follow(Mode::Auto);
    run.known.once.follow(Mode::Open);
    assert_eq!([said(), said()], [true, false]);
    run.known.once.forget();
    assert_eq!([said(), said()], [true, false]);
    Ok(())
}

#[test]
fn gits_own_files_are_counted_and_a_moved_ref_is_named() {
    let paths = [
        ".git/FETCH_HEAD",
        ".git/HEAD",
        ".git/logs/HEAD",
        ".git/logs/refs/remotes/origin/main",
        ".git/objects/ab/cdef",
        ".git/refs/remotes/origin/main",
        ".git/refs/tags/v1",
        "src/a.rs",
    ]
    .map(PathBuf::from);
    assert_eq!(
        super::super::said::first(&paths),
        ".git/HEAD, .git/refs/remotes/origin/main, .git/refs/tags/v1, src/a.rs, and 4 of Git's own files"
    );
    assert_eq!(
        super::super::said::first(&paths[..1]),
        "1 of Git's own files"
    );
}
