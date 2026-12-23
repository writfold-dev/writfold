//! What a result says of the folders Git ignores (#955).
use super::*;

/// A tool over a tree with one tracked file and an ignored `target/`.
fn built(name: &str) -> Result<Guarded<Run>, String> {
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
    let ask = |line: &str, args| run.run(&call(line, args), &mut |_| {}).text;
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
    let args = serde_json::json!({"folders": [folder], "why": "a test"});
    let by_folder = ask("echo 3 > target/debug/out", args);
    assert!(
        !by_folder.contains("changed nothing on disk"),
        "{by_folder}"
    );
    let edit = ask("echo b >> src/lib.rs", serde_json::json!({"write": true}));
    assert!(edit.contains("changed 1 file: src/lib.rs"), "{edit}");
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
        run.run(&call(line, args), &mut |_| {}).text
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
    assert!(beside.contains("changed 1 file: src/more.rs"), "{beside}");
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
    let said = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    assert!(said.text.contains("changes unknown"), "{}", said.text);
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
