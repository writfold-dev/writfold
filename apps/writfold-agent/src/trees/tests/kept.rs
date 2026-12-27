//! Trees that hold what no commit does.
use super::*;

#[test]
fn a_tree_with_files_that_no_commit_holds_is_kept_and_said() -> TestResult {
    for name in ["held", "bare"] {
        let (_dir, main) = repo(&format!("kept-{name}"))?;
        let root = {
            let trees = trees_for(&main);
            trees.grow(KID, 1);
            let root = trees.root(KID, &main)?;
            inner(&root.join(name), name == "held")?;
            std::fs::write(root.join("c"), "kid\n").map_err(|e| e.to_string())?;
            let line = trees.seal(KID);
            assert!(line.contains("changed=1: c"), "{line}");
            let left = format!("left out of the commit: \"{name}\"\n# the tree is kept");
            assert!(line.contains(&left), "{line}");
            assert!(line.contains(&root.display().to_string()), "{line}");
            assert_eq!(trees.take(KID, &main)?, ["c"]);
            root
        };
        let kept = std::fs::read_to_string(root.join(name).join("work"));
        assert_eq!(kept.map_err(|e| e.to_string())?, "kept\n");
        assert!(!main.join(name).exists());
    }
    Ok(())
}

#[test]
fn files_in_an_empty_submodule_folder_keep_the_tree() -> TestResult {
    let (_dir, main) = repo("in-submodule")?;
    inner(&main.join("sub"), true)?;
    sh(&main, &["add", "sub"])?;
    sh(&main, &["commit", "-qm", "sub"])?;
    let root = {
        let trees = trees_for(&main);
        trees.grow(KID, 1);
        let root = trees.root(KID, &main)?;
        std::fs::write(root.join("sub/made"), "kid\n").map_err(|e| e.to_string())?;
        let line = trees.seal(KID);
        assert!(line.contains("commit=none"), "{line}");
        assert!(line.contains("\"sub\"\n# the tree is kept"), "{line}");
        root
    };
    assert!(root.join("sub/made").is_file());
    Ok(())
}
