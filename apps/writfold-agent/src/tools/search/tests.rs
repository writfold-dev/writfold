use super::walk::matches as glob_match;
use super::*;
use std::process::Command as Cmd;
use writfold_harness::{
    id::{AgentId, CallId},
    tool::{Coverage, Status},
};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<(Dir, PathBuf), String> {
    let at = Dir::new(&format!("search-{name}")).map_err(|e| e.to_string())?;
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
            .arg(at.path())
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
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

fn call(subject: &str, args: serde_json::Value) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "search".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: args.to_string(),
    }
}

fn run(tool: &Search, subject: &str, args: serde_json::Value) -> Outcome {
    crate::tools::done(tool, &call(subject, args))
}

/// The search tool over `tree`.
fn over(tree: PathBuf) -> Search {
    Search {
        work: Default::default(),
        trees: Default::default(),
        stops: Default::default(),
        tree,
    }
}

#[test]
fn matches_come_in_sorted_path_and_file_order_with_ignored_files_counted_not_read() -> TestResult {
    let (_dir, found) = tree("basic")?;
    // A second file under the ignored `out/`: the folder still counts once.
    std::fs::write(found.join("out/more.txt"), "TODO generated\n").map_err(|e| e.to_string())?;
    let tool = over(found);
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
    let (_dir, root) = tree("complete")?;
    std::fs::remove_dir_all(root.join("out")).map_err(|e| e.to_string())?;
    std::fs::remove_file(root.join("run.log")).map_err(|e| e.to_string())?;
    let tool = over(root.clone());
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
    let (_dir, found) = tree("cut")?;
    let tool = over(found);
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
    let (_dir, found) = tree("modes")?;
    let tool = over(found);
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
    // `**/` ends where a folder does.
    assert!(!glob_match("**/a.rs", "src/data.rs"));
    // With no `/` a glob is a file's name, at any depth (#914).
    assert!(glob_match("*.md", "src/notes.md") && glob_match("a.rs", "src/deep/a.rs"));
}

/// #914: the calls that read as "nothing here", over a tree with a folder
/// and a file of the same stem.
#[test]
fn a_listing_says_what_the_model_takes_it_to_say() -> TestResult {
    let guard = Dir::new("listing").map_err(|e| e.to_string())?;
    let root = std::fs::canonicalize(&*guard).map_err(|e| e.to_string())?;
    for file in [
        "README.md",
        "ledgerlite.py",
        "ledgerlite/a.py",
        "ledgerlite/io/b.py",
    ] {
        let file = root.join(file);
        file.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .map_err(|e| e.to_string())?;
        std::fs::write(file, "x = 1\n").map_err(|e| e.to_string())?;
    }
    let tool = over(root);
    let list = |paths: &str, args| run(&tool, &format!("--paths {paths}"), args);
    let (all, inside) = (
        "README.md\nledgerlite.py\nledgerlite/a.py\nledgerlite/io/b.py\n",
        "ledgerlite/a.py\nledgerlite/io/b.py\n",
    );
    for (paths, rows) in [
        ("*", all),
        ("**", all),
        (".", all),
        (
            "*.py",
            "ledgerlite.py\nledgerlite/a.py\nledgerlite/io/b.py\n",
        ),
        ("ledgerlite", inside),
        ("ledgerlite/", inside),
        ("./ledgerlite/", inside),
        ("ledgerlite/*", "ledgerlite/a.py\n"),
        ("ledgerlite/**/*.py", inside),
    ] {
        let out = list(paths, serde_json::json!({}));
        let (got, _) = out.text.split_once("# ").ok_or("no last line")?;
        assert_eq!(got, rows, "{paths}");
        assert_eq!(out.receipt.coverage, Coverage::Whole, "{paths}");
    }
    // Cut: partial, how many are left, and the call for them, as it is made.
    let cut = list("*", serde_json::json!({"limit": 3}));
    assert_eq!(cut.receipt.coverage, Coverage::Partial { left: 1 });
    let next = r#"next: search {"limit":3,"offset":3,"path":".","paths":"*"}"#;
    assert!(cut.text.trim_end().ends_with(next), "{}", cut.text);
    let none = list("ledgerlite/*.rs", serde_json::json!({}));
    assert!(
        none.text.contains("0 of 0 paths shown; looked at 3 files"),
        "{}",
        none.text
    );
    assert!(
        none.text.ends_with("next: search {\"paths\":\"*.rs\"}\n"),
        "{}",
        none.text
    );
    let none = list("*.rs", serde_json::json!({}));
    assert!(none.text.contains("looked at 4 files"), "{}", none.text);
    assert!(
        none.text.ends_with("next: search {\"paths\":\"*\"}\n"),
        "{}",
        none.text
    );
    // The same for a text search that filters by name.
    let text = run(&tool, "x = 1", serde_json::json!({"glob": "b.py"}));
    assert!(
        text.text.starts_with("ledgerlite/io/b.py#L1: x = 1\n"),
        "{}",
        text.text
    );
    let none = run(&tool, "x = 1", serde_json::json!({"glob": "*.rs"}));
    assert!(
        none.text.contains("no file here matches *.rs\n"),
        "{}",
        none.text
    );
    Ok(())
}

/// The budget check (#533): 100,000 files, p95 of warm runs. Run by hand with
/// `WRITFOLD_SEARCH_TREE=<dir> cargo test --release -- search_budget`; without
/// the variable it does nothing.
#[test]
fn search_budget() -> TestResult {
    let Some(dir) = std::env::var_os("WRITFOLD_SEARCH_TREE") else {
        return Ok(());
    };
    let tool = over(std::fs::canonicalize(dir).map_err(|e| e.to_string())?);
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
    // The issue's budget: p95 of warm runs at most 300 ms over 100,000 files.
    let budget = std::time::Duration::from_millis(300);
    assert!(p95 <= budget, "p95 {p95:?} is over the {budget:?} budget");
    Ok(())
}

#[test]
fn the_whole_file_precheck_never_changes_what_a_line_search_finds() -> TestResult {
    let (_dir, root) = tree("precheck")?;
    std::fs::write(root.join("crlf.txt"), "alpha\r\nbeta needle\r\n").map_err(|e| e.to_string())?;
    let tool = over(root);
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

/// #871: a home folder was walked whole for `--paths *`, and Esc could not
/// stop it.
#[test]
fn a_walk_is_bounded_goes_no_deeper_than_its_glob_and_can_be_stopped() -> TestResult {
    use super::walk::{Bounds, Cut, files};
    let (_dir, root) = tree("bounded")?;
    for n in 0..30 {
        let deep = root.join(format!("deep/{n}/x"));
        std::fs::create_dir_all(&deep).map_err(|e| e.to_string())?;
        std::fs::write(deep.join("f.txt"), "TODO").map_err(|e| e.to_string())?;
    }
    let go = AtomicBool::new(false);
    let few = |entries| Bounds {
        entries,
        ..Bounds::standard(&go)
    };
    // `src/*.rs` needs only the top level and `src`.
    let two = files(&root, &root, Some("src/*.rs"), &few(60));
    assert!(two.files.contains(&"src/b.rs".to_owned()) && two.cut.is_none());
    // Cut: what is nearest the top was seen, and the same again.
    let cut = files(&root, &root, None, &few(45));
    assert_eq!(cut.cut, Some(Cut::Entries(45)));
    assert!(cut.files.contains(&"src/a.rs".to_owned()));
    assert_eq!(cut, files(&root, &root, None, &few(45)));
    // Stopped, from before the search began.
    let tool = over(root);
    tool.cancel(&call("TODO", serde_json::json!({})));
    let out = run(&tool, "TODO", serde_json::json!({}));
    assert_eq!(out.status, Status::Error);
    assert!(out.text.contains("stopped by the operator"), "{}", out.text);
    let again = run(&tool, "TODO", serde_json::json!({}));
    assert_eq!(again.status, Status::Ok, "a stop is for one call");
    Ok(())
}

/// #1912: `search` tool description distinguishes skipped files (partial
/// coverage without pagination) from cut/stopped-early results (which emit
/// `next:`), and output for `cut == 0` with ignored files states there are no
/// more pages instead of implying pagination.
#[test]
fn search_description_and_partial_ignored_output_agree() -> TestResult {
    let defs = crate::provider::tool_definitions();
    let search_def = defs
        .iter()
        .find(|d| d["name"] == "search")
        .ok_or("no search tool")?;
    let desc = search_def["description"].as_str().unwrap_or_default();
    assert!(
        desc.contains(
            "Any skip or cut makes coverage partial; only cut or stopped-early results emit `next:`"
        ),
        "{desc}"
    );
    let (_dir, found) = tree("partial-ignored")?;
    let tool = over(found);
    let out = run(&tool, "TODO", serde_json::json!({}));
    assert_eq!(out.receipt.coverage, Coverage::Partial { left: 2 });
    assert!(
        out.text
            .contains("matches cut 0; no more pages (partial due to skipped files)"),
        "{}",
        out.text
    );
    assert!(
        !out.text.contains("next: search"),
        "exhausted search with only ignored skips must not emit next:: {}",
        out.text
    );
    Ok(())
}
