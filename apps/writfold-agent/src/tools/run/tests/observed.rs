//! What a result says of the folders Git ignores (#955).
use super::*;

/// A tool over a tree with one tracked file and an ignored `target/`.
pub(super) fn built(name: &str) -> Result<Guarded<Run>, String> {
    let run = tool(name)?;
    let put = |path: &str, text: &str| {
        std::fs::create_dir_all(run.tree.join(path).parent().ok_or("no parent")?)
            .and_then(|()| std::fs::write(run.tree.join(path), text))
            .map_err(|e| e.to_string())
    };
    put(".gitignore", "target/\n")?;
    put("src/lib.rs", "fn a() {}\n")?;
    put("target/debug/out", "1")?;
    Ok(run)
}

const NOT_OBSERVED: &str = "not observed: target/ (ignored by Git)\n";

#[test]
fn an_ignored_folder_is_named_and_a_write_into_it_is_not_called_no_change() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("observed")?;
    // Each result as a model that has read none before (#1583).
    let ask = |line: &str, args| {
        run.known.once.forget();
        run.run_given(&call(line, args), &mut |_| {}).text
    };
    let read = ask("true", serde_json::json!({}));
    assert!(read.contains("\nchanged nothing on disk\n"), "{read}");
    assert!(read.contains(NOT_OBSERVED), "{read}");
    let into = ask(
        "echo 2 > target/debug/out",
        serde_json::json!({"write": true}),
    );
    assert!(
        into.contains("changed nothing outside the folders not observed\n"),
        "{into}"
    );
    assert!(into.contains(NOT_OBSERVED), "{into}");
    // A folder asked for by itself is somewhere to write too.
    let folder = run.tree.join("target").display().to_string();
    let args = serde_json::json!({"write": [folder], "why": "a test"});
    let asked = call("echo 3 > target/debug/out", args);
    run.approve(&asked);
    run.known.once.forget();
    let by_folder = run.run_given(&asked, &mut |_| {}).text;
    assert!(
        by_folder.contains("changed nothing outside the folders not observed\n"),
        "{by_folder}"
    );
    let edit = ask("echo b >> src/lib.rs", serde_json::json!({"write": true}));
    assert!(
        edit.contains("changed while it ran: 1 file")
            && edit.contains("src/lib.rs")
            && edit.contains("sha256 "),
        "{edit}"
    );
    // A build folder a command makes is left out as soon as Git ignores it,
    // and one the command newly ignores, having been walked, is not.
    let made = ask(
        "mkdir -p sub/target && echo x > sub/target/f && echo src/ >> .gitignore && echo x > src/new.rs",
        serde_json::json!({"write": true}),
    );
    assert!(made.contains("src/new.rs"), "{made}");
    assert!(!made.contains("sub/target/f"), "{made}");
    assert!(
        made.contains("not observed: sub/target/, target/ (ignored by Git)"),
        "{made}"
    );
    Ok(())
}

#[test]
fn a_rewrite_with_the_same_bytes_is_counted_apart() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("rewritten")?;
    let ask = |line: &str| {
        let args = serde_json::json!({"write": true});
        run.run_given(&call(line, args), &mut |_| {}).text
    };
    let moved = "cp src/lib.rs src/new && mv src/new src/lib.rs";
    let alone = ask(moved);
    assert!(
        alone.contains("changed nothing outside the folders not observed\n"),
        "{alone}"
    );
    assert!(
        alone.contains("1 file rewritten with the same bytes\n"),
        "{alone}"
    );
    let beside = ask(&format!("{moved} && echo b > src/more.rs"));
    assert!(
        beside.contains("changed while it ran: 1 file") && beside.contains("src/more.rs"),
        "{beside}"
    );
    assert!(
        beside.contains("1 file rewritten with the same bytes\n"),
        "{beside}"
    );
    assert_eq!(run.seen.generation(&run.tree.join("src/lib.rs")), 0);
    Ok(())
}

#[test]
fn a_git_that_does_not_answer_leaves_the_changes_unknown() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("unanswered")?;
    std::fs::write(run.tree.join(".git/config"), "[core\n").map_err(|e| e.to_string())?;
    let said = run.run_given(&call("true", serde_json::json!({})), &mut |_| {});
    let told = "changes unknown: Git failed when asked what it ignores\nnext: run `git status`";
    assert!(said.text.contains(told), "{}", said.text);
    // Later ones give the cause in one line.
    let again = run.run_given(&call("true", serde_json::json!({})), &mut |_| {});
    let line = "changes unknown: Git failed when asked what it ignores\n";
    assert!(again.text.contains(line), "{}", again.text);
    assert!(
        !again.text.contains("next: run `git status`"),
        "{}",
        again.text
    );
    Ok(())
}

/// Measurement, not a check (#536): what one command's inventory costs on a
/// real tree, walked twice (before and after) against once (after, the
/// before standing from the last command). Run with
/// `WRITFOLD_MEASURE_TREE=<tree with a built target/> cargo test --release -p writfold-agent
/// -- --nocapture measure_the_inventory`; note the machine's load. Without the
/// variable it does nothing.
#[test]
fn measure_the_inventory_saving() -> TestResult {
    let Some(root) = std::env::var_os("WRITFOLD_MEASURE_TREE") else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let walk = || {
        let at = Instant::now();
        let inventory = inventory::take(&root, &root);
        (at.elapsed(), inventory)
    };
    let mut times: Vec<Duration> = Vec::new();
    let mut last = None;
    for _ in 0..7 {
        let (took, inventory) = walk();
        times.push(took);
        last = Some(inventory);
    }
    times.sort();
    let inventory = last.ok_or("no walk")?;
    let median = times[times.len() / 2];
    // What a command that may write adds (#1337): the nested repositories
    // of the walk, and those under ignored folders.
    let mut adds: Vec<Duration> = (0..7)
        .map(|_| {
            let at = Instant::now();
            let mut more = sandbox::Folders::default();
            let watched = super::repos::protect(&mut more, &root, &inventory, &Default::default());
            let (kept, took) = (more.keep.len(), at.elapsed());
            eprintln!("kept {kept}, watched changed {}", watched.changed().len());
            took
        })
        .collect();
    adds.sort();
    eprintln!("nested repositories: median {:?}", adds[adds.len() / 2]);
    let known = inventory::Known::default();
    let whole = |limit| {
        let at = Instant::now();
        let inventory = inventory::whole(&root, limit);
        (at.elapsed(), inventory.entries.len(), inventory.complete)
    };
    eprintln!(
        "nothing left out: to the limit {:?} | with no limit {:?} (took, entries, complete)",
        whole(inventory::LIMIT),
        whole(usize::MAX),
    );
    let kept = Arc::new(inventory);
    known.keep(Arc::clone(&kept), 0);
    let at = Instant::now();
    let (_, cached) = known.before((&root, &root), 0, true);
    let cheap = at.elapsed();
    eprintln!(
        "entries {} complete {} | one walk: median {median:?} (min {:?}, max {:?}) | \
         before: two walks ~ {:?}, after: one walk + cached before ({cached}) {cheap:?} ~ {:?}",
        kept.entries.len(),
        kept.complete,
        times[0],
        times[times.len() - 1],
        median * 2,
        median + cheap,
    );
    Ok(())
}

/// A repository at `at`, with `ignored` in the tree's `.gitignore`.
pub(super) fn repository(at: &Path, ignored: &str, tree: &Path) -> TestResult {
    std::fs::write(tree.join(".gitignore"), ignored).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(at.join(".git/hooks")).map_err(|e| e.to_string())?;
    std::fs::write(at.join(".git/config"), "[core]\n").map_err(|e| e.to_string())
}

/// Run `line`, and have another program write `path` once it has started.
fn beside(run: &Guarded<Run>, line: &str, args: serde_json::Value, path: &str) -> Outcome {
    let file = run.tree.join(path);
    let mut done = false;
    run.run_given(
        &call(&format!("echo go; sleep 0.5; {line}"), args),
        &mut |_| {
            if !done {
                done = std::fs::write(&file, "another program\n").is_ok();
            }
        },
    )
}

#[test]
fn what_another_program_writes_is_never_the_contained_commands() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("beside-read")?;
    let read = beside(&run, "true", serde_json::json!({}), "src/lib.rs");
    assert_eq!(read.status, Status::Ok, "{}", read.text);
    assert!(
        read.text.contains(
            "\nchanged nothing on disk\nmeanwhile 1 path changed that this command could not write: src/lib.rs\n"
        ),
        "{}",
        read.text
    );
    // A writer: its own file is listed and credited, `.git` is set aside.
    let run = built("beside-write")?;
    let write = serde_json::json!({"write": true});
    let wrote = beside(&run, "echo x > src/new.rs", write, ".git/marker");
    assert_eq!(wrote.status, Status::Ok, "{}", wrote.text);
    assert!(
        wrote.text.contains("changed while it ran: 1 file")
            && wrote.text.contains("src/new.rs")
            && wrote.text.contains(
                "\nmeanwhile 1 path changed that this command could not write: 1 of Git's own files\n"
            ),
        "{}",
        wrote.text
    );
    let credited = run.seen.shell_taken(CallId(1)).and_then(|(_, files)| files);
    assert_eq!(credited, Some(vec![run.tree.join("src/new.rs")]));
    Ok(())
}

#[test]
fn a_change_where_the_sandbox_guards_nothing_is_still_the_commands() -> TestResult {
    if !contained() {
        return Ok(());
    }
    // A repository under a folder Git ignores is writable (#1337).
    let run = built("ignored-git")?;
    repository(&run.tree.join("out/clone"), "out/\n", &run.tree)?;
    let ask = |line: &str, args| run.run_given(&call(line, args), &mut |_| {});
    let hooked = ask(
        "echo x > out/clone/.git/hooks/pre-commit",
        serde_json::json!({"write": true}),
    );
    assert!(hooked.text.contains("violation"), "{}", hooked.text);
    assert!(
        hooked.text.contains("out/clone/.git/hooks/pre-commit"),
        "{}",
        hooked.text
    );
    // The same bytes again are no change, and its removal is none.
    for line in [
        "cp out/clone/.git/config c && cp c out/clone/.git/config && rm c",
        "rm -rf out",
    ] {
        let quiet = ask(line, serde_json::json!({"write": true}));
        assert_eq!(quiet.status, Status::Ok, "{line}: {}", quiet.text);
        assert!(!quiet.text.contains("violation"), "{line}: {}", quiet.text);
    }
    // So is a `.writfold/` that was not there to be bound.
    let run = built("made-writfold")?;
    std::fs::remove_dir_all(run.tree.join(".writfold")).map_err(|e| e.to_string())?;
    let ask = |line: &str, args| run.run_given(&call(line, args), &mut |_| {});
    let made = ask(
        "mkdir .writfold && echo x > .writfold/harness.toml",
        serde_json::json!({"write": true}),
    );
    assert!(made.text.contains("violation"), "{}", made.text);
    // And a folder asked for by name, without a write of the tree.
    let folder = run.tree.join("src").display().to_string();
    let args = serde_json::json!({"write": [folder], "why": "a test"});
    let asked = call("echo x > src/named.rs", args);
    run.approve(&asked);
    let named = run.run_given(&asked, &mut |_| {});
    assert!(named.text.contains("violation"), "{}", named.text);
    Ok(())
}

#[test]
fn a_kb_below_a_folder_that_was_moved_is_not_guarded() -> TestResult {
    let dir = Dir::new("run-guard").map_err(|e| e.to_string())?;
    let tree = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let kb = tree.join("docs/kb");
    std::fs::create_dir_all(&kb).map_err(|e| e.to_string())?;
    std::fs::write(kb.join("record"), "x").map_err(|e| e.to_string())?;
    let at = blame::Mounts {
        tree: &tree,
        kb: &kb,
        contained: true,
        write: true,
        folders: &[],
        kept: &[],
        watched: &Default::default(),
    };
    let record = std::path::Path::new("docs/kb/record");
    let before = inventory::whole(&tree, inventory::LIMIT);
    let after = inventory::whole(&tree, inventory::LIMIT);
    assert_eq!(
        blame::place(record, &at, (&before, &after)),
        Landed::Reserved
    );
    std::fs::rename(tree.join("docs"), tree.join("moved")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&kb).map_err(|e| e.to_string())?;
    let after = inventory::whole(&tree, inventory::LIMIT);
    assert_eq!(
        blame::place(record, &at, (&before, &after)),
        Landed::Unguarded
    );
    Ok(())
}

#[test]
fn more_than_64_changed_files_names_overflow_without_digests_1740() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("overflow-1740")?;
    let cmd = "i=1; while [ $i -le 66 ]; do echo $i > src/f_$i.txt; i=$((i+1)); done";
    let out = run.run_given(&call(cmd, serde_json::json!({"write": true})), &mut |_| {});
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(
        out.text.contains("changed while it ran: 66 files"),
        "{}",
        out.text
    );
    assert!(out.text.contains("(digest omitted)"), "{}", out.text);
    assert!(
        out.text
            .contains("digests omitted beyond 64 files / 16 MiB"),
        "{}",
        out.text
    );
    assert_eq!(
        out.text.matches("(digest omitted)").count(),
        2,
        "{}",
        out.text
    );
    Ok(())
}
