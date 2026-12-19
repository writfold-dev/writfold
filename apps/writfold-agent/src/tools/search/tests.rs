use super::walk::glob_match;
use super::*;
use std::process::Command as Cmd;
use writfold_harness::id::{AgentId, CallId};

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<PathBuf, String> {
    let at = std::env::temp_dir().join(format!("writfold-search-{}-{name}", std::process::id()));
    drop(std::fs::remove_dir_all(&at));
    std::fs::create_dir_all(at.join("src")).map_err(|e| e.to_string())?;
    let put =
        |path: &str, text: &[u8]| std::fs::write(at.join(path), text).map_err(|e| e.to_string());
    put("src/a.rs", b"fn main() {\n    // TODO one\n}\n")?;
    put("src/b.rs", b"// TODO two\n// todo lower\n")?;
    put("notes.md", b"TODO three\n")?;
    put(".gitignore", b"out/\n*.log\n")?;
    let git = |args: &[&str]| {
        Cmd::new("git")
            .arg("-C")
            .arg(&at)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    git(&["init", "-q"])?;
    git(&["add", "-A"])?;
    git(&["commit", "-q", "-m", "fixture"])?;
    std::fs::create_dir_all(at.join("out")).map_err(|e| e.to_string())?;
    put("out/gen.txt", b"TODO generated\n")?;
    put("run.log", b"TODO log\n")?;
    std::fs::canonicalize(&at).map_err(|e| e.to_string())
}

fn call(subject: &str, args: serde_json::Value) -> Call {
    Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "search".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: args.to_string(),
    }
}

fn run(tool: &Search, subject: &str, args: serde_json::Value) -> Outcome {
    tool.run(&call(subject, args), &mut |_| {})
}

#[test]
fn matches_come_in_sorted_path_and_file_order_with_ignored_files_counted_not_read() -> TestResult {
    let tool = Search {
        tree: tree("basic")?,
    };
    let out = run(&tool, "TODO", serde_json::json!({}));
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    let rows: Vec<&str> = out.text.lines().take(3).collect();
    assert_eq!(
        rows,
        [
            "notes.md#L1: TODO three",
            "src/a.rs#L2:     // TODO one",
            "src/b.rs#L1: // TODO two"
        ]
    );
    // out/gen.txt and run.log are ignored: counted, never shown.
    assert!(!out.text.contains("generated") && !out.text.contains("log\n"));
    assert!(
        out.text
            .contains("skipped 2 (too_large 0, not_text 0, unreadable 0, ignored 2)"),
        "{}",
        out.text
    );
    assert_eq!(out.receipt.coverage, Coverage::Partial { left: 2 });
    assert_eq!(out.receipt.lines, None);
    // The same tree gives the same bytes.
    assert_eq!(run(&tool, "TODO", serde_json::json!({})), out);
    Ok(())
}

#[test]
fn a_search_with_nothing_skipped_or_cut_is_complete_and_any_gap_makes_it_partial() -> TestResult {
    let root = tree("complete")?;
    std::fs::remove_dir_all(root.join("out")).map_err(|e| e.to_string())?;
    std::fs::remove_file(root.join("run.log")).map_err(|e| e.to_string())?;
    let tool = Search { tree: root.clone() };
    let whole = run(&tool, "TODO", serde_json::json!({}));
    assert_eq!(whole.receipt.coverage, Coverage::Whole, "{}", whole.text);
    // A file that is not text is a counted gap.
    std::fs::write(root.join("blob.bin"), [0xff, 0xfe, 0, 1]).map_err(|e| e.to_string())?;
    let gap = run(&tool, "TODO", serde_json::json!({}));
    assert!(gap.text.contains("not_text 1"), "{}", gap.text);
    assert_eq!(gap.receipt.coverage, Coverage::Partial { left: 1 });
    // A file over the size limit is a counted gap, not read.
    std::fs::write(root.join("big.txt"), vec![b'x'; 1024 * 1024 + 1]).map_err(|e| e.to_string())?;
    let big = run(&tool, "TODO", serde_json::json!({}));
    assert!(big.text.contains("too_large 1"), "{}", big.text);
    assert_eq!(big.receipt.coverage, Coverage::Partial { left: 2 });
    Ok(())
}

#[test]
fn a_cut_result_counts_what_it_left_and_ends_with_the_step_for_the_rest() -> TestResult {
    let tool = Search { tree: tree("cut")? };
    let first = run(&tool, "TODO", serde_json::json!({"limit": 2}));
    assert!(
        first.text.contains("2 of 3 matches shown"),
        "{}",
        first.text
    );
    assert!(first.text.contains("matches cut 1"), "{}", first.text);
    assert!(first.text.contains("\"offset\":2"), "{}", first.text);
    let rest = run(&tool, "TODO", serde_json::json!({"limit": 2, "offset": 2}));
    assert!(rest.text.starts_with("src/b.rs#L1:"), "{}", rest.text);
    assert!(rest.text.contains("matches cut 0"), "{}", rest.text);
    Ok(())
}

#[test]
fn literal_regex_glob_and_paths_modes() -> TestResult {
    let tool = Search {
        tree: tree("modes")?,
    };
    // Literal: a regex metacharacter means itself.
    assert!(
        run(&tool, "fn main()", serde_json::json!({}))
            .text
            .contains("src/a.rs#L1:")
    );
    let re = run(&tool, "TODO (one|two)", serde_json::json!({"regex": true}));
    assert!(
        re.text.contains("src/a.rs") && re.text.contains("src/b.rs") && !re.text.contains("notes"),
        "{}",
        re.text
    );
    let bad = run(&tool, "(", serde_json::json!({"regex": true}));
    assert_eq!(bad.status, Status::Error);
    assert!(bad.text.contains("next: search"), "{}", bad.text);
    let glob = run(&tool, "TODO", serde_json::json!({"glob": "src/*.rs"}));
    assert!(
        glob.text.starts_with("src/a.rs") && !glob.text.contains("notes.md"),
        "{}",
        glob.text
    );
    let paths = run(&tool, "--paths src/*", serde_json::json!({}));
    assert!(
        paths.text.starts_with("src/a.rs\nsrc/b.rs\n"),
        "{}",
        paths.text
    );
    let sub = run(&tool, "TODO", serde_json::json!({"path": "src"}));
    assert!(sub.text.starts_with("src/a.rs#L2"), "{}", sub.text);
    let outside = run(&tool, "x", serde_json::json!({"path": "../.."}));
    assert_eq!(outside.status, Status::Error);
    Ok(())
}

#[test]
fn globs_keep_stars_inside_a_name_and_double_stars_cross_directories() {
    assert!(glob_match("src/*", "src/a.rs"));
    assert!(!glob_match("src/*", "src/deep/a.rs"));
    assert!(glob_match("**/*.rs", "src/deep/a.rs"));
    assert!(glob_match("src/**", "src/deep/a.rs"));
    assert!(glob_match("*.md", "notes.md"));
    assert!(glob_match("a?c", "abc") && !glob_match("a?c", "a/c"));
    assert!(!glob_match("*.md", "src/notes.md"));
}

/// The budget check (#533): 100,000 files, p95 of warm runs. Run by hand with
/// `WRITFOLD_SEARCH_TREE=<dir> cargo test --release -- --ignored search_budget`.
#[test]
#[ignore = "needs a generated tree"]
fn search_budget() -> TestResult {
    let Some(dir) = std::env::var_os("WRITFOLD_SEARCH_TREE") else {
        return Ok(());
    };
    let tool = Search {
        tree: std::fs::canonicalize(dir).map_err(|e| e.to_string())?,
    };
    let mut times = Vec::new();
    for _ in 0..21 {
        let start = std::time::Instant::now();
        let out = run(&tool, "needle_text", serde_json::json!({}));
        times.push(start.elapsed());
        assert_eq!(out.status, Status::Ok);
    }
    times.sort();
    let p95 = times.get(19).copied().unwrap_or_default();
    eprintln!("search_budget p50={:?} p95={:?}", times.get(10), p95);
    Ok(())
}

#[test]
fn the_whole_file_precheck_never_changes_what_a_line_search_finds() -> TestResult {
    let root = tree("precheck")?;
    std::fs::write(root.join("crlf.txt"), "alpha\r\nbeta needle\r\n").map_err(|e| e.to_string())?;
    let tool = Search { tree: root };
    let hit = run(&tool, "needle", serde_json::json!({"glob": "crlf.txt"}));
    assert!(
        hit.text.starts_with("crlf.txt#L2: beta needle\n"),
        "{}",
        hit.text
    );
    // A needle that spans two lines matches no line, in either path.
    for needle in ["alpha\nbeta", "alpha\r\nbeta", "needle\r"] {
        let none = run(&tool, needle, serde_json::json!({"glob": "crlf.txt"}));
        assert!(
            none.text.contains("0 of 0 matches shown"),
            "{needle:?}: {}",
            none.text
        );
    }
    Ok(())
}

fn git_in(at: &std::path::Path, args: &[&str]) -> TestResult {
    Cmd::new("git")
        .arg("-C")
        .arg(at)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Git's list and the walk agree on every kind of entry: tracked, untracked,
/// ignored (a file and a directory), deleted from the tree, a link, an
/// untracked nested repository and a tracked one (a gitlink), and a root
/// that is a subdirectory.
#[test]
fn the_git_list_and_the_walk_give_the_same_files_and_counts() -> TestResult {
    let root = tree("listed")?;
    let put = |path: &str, text: &str| -> TestResult {
        let at = root.join(path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(at, text).map_err(|e| e.to_string())
    };
    put("untracked.txt", "TODO u\n")?;
    put("src/new.rs", "TODO n\n")?;
    put("out/deep/more.txt", "TODO\n")?;
    put("tmp/keep.log", "x\n")?;
    put("gone.txt", "TODO g\n")?;
    git_in(&root, &["add", "gone.txt"])?;
    git_in(&root, &["commit", "-q", "-m", "gone"])?;
    std::fs::remove_file(root.join("gone.txt")).map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink("notes.md", root.join("link.md")).map_err(|e| e.to_string())?;
    // An untracked nested repository, and a tracked one.
    for name in ["nested", "sub"] {
        put(&format!("{name}/inner.txt"), "TODO inner\n")?;
        put(&format!("{name}/.gitignore"), "skip.txt\n")?;
        put(&format!("{name}/skip.txt"), "TODO skip\n")?;
        git_in(&root.join(name), &["init", "-q"])?;
        git_in(&root.join(name), &["add", "inner.txt"])?;
        git_in(&root.join(name), &["commit", "-q", "-m", "inner"])?;
    }
    git_in(&root, &["add", "sub"])?;
    for sub in [None, Some("src"), Some("nested"), Some("sub")] {
        let at = sub.map_or(root.clone(), |name| root.join(name));
        let listed = walk::files(&root, &at);
        let walked = walk::walk_files(&root, &at);
        assert_eq!(listed, walked, "root {sub:?}");
    }
    let all = walk::files(&root, &root);
    assert!(all.files.contains(&"untracked.txt".to_owned()));
    assert!(all.files.contains(&"nested/inner.txt".to_owned()));
    assert!(all.files.contains(&"sub/inner.txt".to_owned()));
    assert!(
        !all.files
            .iter()
            .any(|f| f == "gone.txt" || f.starts_with("out/"))
    );
    assert!(!all.files.iter().any(|f| f.ends_with(".log")));
    assert!(all.unreadable >= 1, "the link");
    assert!(all.ignored >= 2, "out/ and the log: {all:?}");
    Ok(())
}

#[test]
fn outside_a_git_work_tree_the_walk_is_used() -> TestResult {
    let at = std::env::temp_dir().join(format!("writfold-search-{}-nogit", std::process::id()));
    drop(std::fs::remove_dir_all(&at));
    std::fs::create_dir_all(at.join("a")).map_err(|e| e.to_string())?;
    std::fs::write(at.join("a/x.txt"), "TODO\n").map_err(|e| e.to_string())?;
    let at = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    let found = walk::files(&at, &at);
    assert_eq!(found.files, ["a/x.txt"]);
    assert_eq!(found, walk::walk_files(&at, &at));
    Ok(())
}
