//! A tree whose HEAD left where it began, where the trees are kept, and
//! what a new one leaves alone.
use super::*;

/// What a child does to its tree's HEAD, and whether a ref holds what it
/// comes to.
const MOVES: [(&[&[&str]], bool); 4] = [
    (&[&["commit", "-q", "--amend", "-m", "amended"]], false),
    (
        &[
            &["checkout", "-q", "--orphan", "new"],
            &["commit", "-q", "-m", "elsewhere"],
            &["checkout", "-q", "--detach"],
            &["branch", "-q", "-D", "new"],
        ],
        false,
    ),
    (
        &[
            &["reset", "-q", "--hard", "HEAD~1"],
            &["commit", "-q", "--allow-empty", "-m", "beside"],
        ],
        false,
    ),
    (&[&["reset", "-q", "--hard", "main~1"]], true),
];

#[test]
fn a_head_that_left_where_its_tree_began_keeps_the_tree() -> TestResult {
    for (nth, (commands, held)) in MOVES.iter().enumerate() {
        let (_dir, main) = repo(&format!("moved-{nth}"))?;
        std::fs::write(main.join("d"), "d\n").map_err(|e| e.to_string())?;
        sh(&main, &["add", "d"])?;
        sh(&main, &["commit", "-qm", "two"])?;
        let trees = trees_for(&main);
        trees.grow(KID, 1);
        let root = trees.root(KID, &main)?;
        for command in *commands {
            sh(&root, command)?;
        }
        let line = trees.seal(KID);
        assert!(
            line.contains("not what the tree began from"),
            "{nth}: {line}"
        );
        assert_eq!(line.contains("in no branch"), !held, "{nth}: {line}");
        assert!(line.contains("# the tree is kept"), "{nth}: {line}");
        drop(trees);
        assert!(root.join("a").is_file(), "{nth}");
    }
    Ok(())
}

#[test]
fn only_work_trees_are_taken_for_trees_where_other_folders_lie() -> TestResult {
    let (_dir, main) = repo("found")?;
    let git = main.join(".git");
    let states = git.join("writfold/trees/s-guard");
    std::fs::create_dir_all(&states).map_err(|e| e.to_string())?;
    std::fs::write(states.join("c1.json"), "{}").map_err(|e| e.to_string())?;
    let earlier = git.join("writfold/trees/s-old-1");
    sh(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &earlier.display().to_string(),
        ],
    )?;
    std::os::unix::fs::symlink(&earlier, git.join("writfold/trees/s-link-1"))
        .map_err(|e| e.to_string())?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let new = trees.root(KID, &main)?;
    assert!(new.starts_with(git.join("writfold/child-trees")), "{new:?}");
    let found: Vec<PathBuf> = crate::trees::left::found(&git).into_iter().collect();
    assert_eq!(found, [new, earlier]);
    Ok(())
}

#[test]
fn a_tree_that_is_there_keeps_what_is_noted_beside_it() -> TestResult {
    let (_dir, main) = repo("noted")?;
    let path = main.join(".git/writfold/child-trees/s-1-1");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    std::fs::write(path.join("work"), "kept\n").map_err(|e| e.to_string())?;
    let notes = ["s-1-1.named", "s-1-1.base"].map(|name| path.with_file_name(name));
    for note in &notes {
        std::fs::write(note, "before\n").map_err(|e| e.to_string())?;
    }
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    assert!(trees.root(KID, &main).is_err(), "the folder was not free");
    drop(trees);
    for note in &notes {
        let kept = std::fs::read_to_string(note).map_err(|e| e.to_string())?;
        assert_eq!(kept, "before\n");
    }
    assert!(path.join("work").is_file());
    Ok(())
}
