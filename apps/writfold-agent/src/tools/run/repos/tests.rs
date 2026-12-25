//! What a look through a work folder finds.
use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn every_repository_below_is_kept_and_counted() -> TestResult {
    let dir = Dir::new("repos")?;
    let init = |at: &str, bare: bool| -> TestResult {
        let mut git = std::process::Command::new("git");
        git.args(["init", "-q"]);
        if bare {
            git.arg("--bare");
        }
        let done = git.arg(dir.join(at)).output()?;
        done.status.success().then_some(()).ok_or("git init".into())
    };
    init("folder", false)?;
    init("folder/one", false)?;
    init("folder/deep/er/two", false)?;
    init("folder/bare.git", true)?;
    init("folder/target/checkout", false)?;
    std::fs::write(dir.join("folder/.gitignore"), "target/\n")?;
    std::fs::create_dir_all(dir.join("folder/one/.writfold"))?;
    std::fs::create_dir_all(dir.join("folder/linked"))?;
    std::fs::write(dir.join("folder/linked/.git"), "gitdir: ../x\n")?;
    let folder = std::fs::canonicalize(dir.join("folder"))?;
    let found = repositories(&folder, &folder);
    for kept in [
        ".git",
        "one/.git",
        "one/.writfold",
        "deep/er/two/.git",
        "bare.git",
        "target/checkout/.git",
        "linked/.git",
    ] {
        assert!(found.keep.contains(&folder.join(kept)), "{kept}: {found:?}");
    }
    assert_eq!(found.count, 5, "{found:?}");
    assert!(!found.cut, "{found:?}");
    Ok(())
}

#[test]
fn a_look_that_reached_its_bound_says_so() {
    let mut held = Inventory::default();
    held.why = Some(Why::Limit {
        limit: LIMIT,
        folder: PathBuf::new(),
        under: 0,
    });
    assert!(of(Path::new("/nonexistent"), &held).cut);
}

#[test]
fn a_nested_repository_git_does_not_ignore_is_kept_and_an_ignored_one_watched() -> TestResult {
    let dir = Dir::new("repos-tree")?;
    let tree = std::fs::canonicalize(&dir)?;
    for repo in [".", "lib/one", "out/clone"] {
        let done = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(tree.join(repo))
            .output()?;
        assert!(done.status.success());
    }
    std::fs::write(tree.join(".gitignore"), "out/\n")?;
    std::fs::create_dir_all(tree.join("lib/linked"))?;
    std::fs::write(tree.join("lib/linked/.git"), "gitdir: ../x\n")?;
    let held = inventory::take(&tree, &tree.join("kb"));
    let mut more = Folders::default();
    let watched = protect(&mut more, &tree, &held);
    more.keep.sort();
    let kept = [tree.join("lib/linked/.git"), tree.join("lib/one/.git")];
    assert_eq!(more.keep, kept);
    assert!(watched.changed().is_empty());
    let clone = tree.join("out/clone/.git");
    std::fs::write(clone.join("index"), "x")?;
    std::fs::remove_file(clone.join("description"))?;
    assert!(watched.changed().is_empty(), "nothing Git runs");
    std::fs::write(clone.join("commondir"), "../x\n")?;
    std::os::unix::fs::symlink("/bin/true", clone.join("hooks/pre-commit"))?;
    let mut changed = watched.changed();
    changed.sort();
    let new = [
        "out/clone/.git/commondir",
        "out/clone/.git/hooks/pre-commit",
    ];
    assert_eq!(changed, new.map(PathBuf::from));
    std::fs::remove_dir_all(tree.join("out"))?;
    assert!(watched.changed().is_empty(), "a repository that is gone");
    Ok(())
}
