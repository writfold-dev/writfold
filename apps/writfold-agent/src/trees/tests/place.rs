//! Where a session's trees are kept.
use super::*;

/// The trees are the project's own: under the directory its repository's
/// work trees share, and nowhere for a folder in no repository.
#[test]
fn trees_are_kept_under_the_projects_shared_git_directory() -> TestResult {
    let (dir, main) = repo("place")?;
    let linked = main.join("linked");
    sh(
        &main,
        &["worktree", "add", "-q", &linked.display().to_string()],
    )?;
    for tree in [&main, &linked] {
        let trees = Trees::of(tree, "s-1");
        assert_eq!(
            trees.kept_under(),
            Some(main.join(".git/writfold/child-trees"))
        );
    }
    let trees = Trees::of(&linked, "s-1");
    trees.grow(KID, 1);
    std::fs::write(trees.root(KID, &linked)?.join("a"), "kid\n").map_err(|e| e.to_string())?;
    // A commit of the child's own is its work too.
    let root = trees.root(KID, &linked)?;
    sh(&root, &["commit", "-q", "-am", "mine"])?;
    let line = trees.seal(KID);
    assert!(line.contains("changed=1: a"), "{line}");
    assert_eq!(trees.take(KID, &linked)?, ["a"]);
    drop(trees);
    let bare = Dir::new("trees-none").map_err(|e| e.to_string())?;
    assert!(!Trees::of(&bare, "s-1").can());
    drop(dir);
    Ok(())
}
