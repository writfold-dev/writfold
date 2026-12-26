use super::*;
use crate::trees::left;

#[test]
fn a_tree_whose_commit_fails_is_kept_and_its_path_said() -> TestResult {
    let (_dir, main) = repo("seal-fails")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let kid = trees.root(KID, &main)?;
    std::fs::write(kid.join("new"), "n\n").map_err(|e| e.to_string())?;
    // A lock a killed Git left: the add cannot write the index.
    let git_dir = read(&kid, &["rev-parse", "--path-format=absolute", "--git-dir"])?;
    std::fs::write(Path::new(&git_dir).join("index.lock"), "").map_err(|e| e.to_string())?;
    let said = trees.seal(KID);
    assert!(said.contains("commit=failed"), "{said}");
    assert!(said.contains("the tree is kept, in"), "{said}");
    let why = trees.take(KID, &main).err().unwrap_or_default();
    assert!(why.starts_with("its commit failed"), "{why}");
    drop(trees);
    assert!(kid.join("new").is_file());
    Ok(())
}

#[test]
fn a_tree_of_a_child_still_running_is_kept_and_said_as_the_session_ends() -> TestResult {
    let (_dir, main) = repo("running")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let kid = trees.root(KID, &main)?;
    std::fs::write(kid.join("made"), "m\n").map_err(|e| e.to_string())?;
    drop(trees);
    assert!(kid.is_dir());
    // As the program does: print, then mark. Not said yet, so not marked.
    let mut said = String::new();
    for (line, named) in left::said_at_exit() {
        said.push_str(&line);
        left::named(&named);
    }
    assert!(said.contains(&kid.display().to_string()), "{said}");
    assert_eq!(trees_for(&main).take_notices(), [""; 0]);
    Ok(())
}

#[test]
fn a_tree_a_killed_session_left_is_named_at_the_next_start_and_once() -> TestResult {
    let (_dir, main) = repo("killed")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let kid = trees.root(KID, &main)?;
    // While its session lives it is nobody's to name.
    assert_eq!(trees_for(&main).take_notices(), [""; 0]);
    std::fs::write(kid.join("made"), "m\n").map_err(|e| e.to_string())?;
    // As a kill leaves it: nothing runs, and the lock is free.
    trees.lock().kids.clear();
    drop(trees);
    // A start that shows no line has named nothing.
    drop(trees_for(&main));
    // A process another test starts holds a copy of every open file until
    // it runs its program, the lock among them: a start may find it held.
    let mut said = String::new();
    for _ in 0..250 {
        said = trees_for(&main).take_notices().join("\n");
        if !said.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(said.contains(&kid.display().to_string()), "{said}");
    assert_eq!(trees_for(&main).take_notices(), [""; 0]);
    Ok(())
}

#[test]
fn what_a_child_wrote_under_an_ignore_rule_is_counted_and_named() -> TestResult {
    let (_dir, main) = repo("ignored")?;
    let why = |e: std::io::Error| e.to_string();
    std::fs::write(main.join(".git/info/exclude"), "*.log\nbuilt/\n").map_err(why)?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let kid = trees.root(KID, &main)?;
    std::fs::create_dir(kid.join("built")).map_err(why)?;
    for name in (0..12)
        .map(|n| format!("{n:02}.log"))
        .chain(["built/out".into()])
    {
        std::fs::write(kid.join(name), "x\n").map_err(why)?;
    }
    let said = trees.seal(KID);
    assert!(said.contains("not in the commit (13): "), "{said}");
    assert!(said.contains("and 3 more"), "{said}");
    Ok(())
}

#[test]
fn a_running_childs_tree_with_nothing_of_its_own_goes() -> TestResult {
    let (_dir, main) = repo("untouched")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let kid = trees.root(KID, &main)?;
    drop(trees);
    assert!(!kid.exists());
    Ok(())
}

/// The commit nobody adopted survives Git's collection in its tree's own
/// HEAD, and neither it nor the snapshot of the operator's uncommitted
/// files goes where the repository is pushed or mirrored.
#[test]
fn a_commit_nobody_adopted_keeps_its_tree_and_nothing_carries_it() -> TestResult {
    let (_dir, main) = repo("unadopted")?;
    let why = |e: std::io::Error| e.to_string();
    std::fs::write(main.join("c"), "uncommitted\n").map_err(why)?;
    let trees = trees_for(&main);
    let mut kids = Vec::new();
    for (agent, name, number) in [(KID, "a", 1), (AgentId(2), "b", 2)] {
        trees.grow(agent, number);
        let kid = trees.root(agent, &main)?;
        std::fs::write(kid.join(name), "w\n").map_err(why)?;
        trees.seal(agent);
        kids.push(kid);
    }
    let [adopted, kept] = <[PathBuf; 2]>::try_from(kids).map_err(|_other_count| "two trees")?;
    let commit = read(&kept, &["rev-parse", "HEAD"])?;
    let snapshot = read(&kept, &["rev-parse", "HEAD^"])?;
    assert_ne!(snapshot, read(&main, &["rev-parse", "HEAD"])?);
    trees.take(KID, &main)?;
    drop(trees);
    assert!(!adopted.exists() && kept.is_dir());
    sh(&main, &["gc", "-q", "--prune=now"])?;
    sh(&main, &["cat-file", "-e", &commit])?;
    let out = Dir::new("trees-mirrored").map_err(why)?;
    let (bare, clone) = (out.join("bare"), out.join("clone"));
    let named = |path: &Path| path.display().to_string();
    sh(&out, &["init", "-q", "--bare", &named(&bare)])?;
    sh(&main, &["push", "-q", "--mirror", &named(&bare)])?;
    // Over Git's own protocol, as from another machine.
    let source = named(&main);
    sh(
        &out,
        &[
            "clone",
            "-q",
            "--mirror",
            "--no-local",
            &source,
            &named(&clone),
        ],
    )?;
    for there in [&bare, &clone] {
        sh(there, &["cat-file", "-e", "refs/heads/main"])?;
        for object in [&commit, &snapshot] {
            assert!(sh(there, &["cat-file", "-e", object]).is_err(), "{there:?}");
        }
    }
    Ok(())
}
