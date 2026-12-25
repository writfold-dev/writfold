//! A child's own tree against a real repository: made under the private Git
//! directory, sealed as one commit, adopted once onto an unmoved base, and
//! never merged (#526).
use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

fn sh(dir: &Path, args: &[&str]) -> Result<String, String> {
    let done = writfold_runtime::testdir::command("git")
        .args([
            "-c",
            "user.name=writfold",
            "-c",
            "user.email=writfold@localhost",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|why| why.to_string())?;
    match done.status.success() {
        true => Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned()),
        false => Err(String::from_utf8_lossy(&done.stderr).into_owned()),
    }
}

/// A repository with one commit and the files `a`, `b` and `c`.
fn repo(name: &str) -> Result<(Dir, PathBuf), String> {
    let dir = Dir::new(&format!("trees-{name}")).map_err(|e| e.to_string())?;
    sh(&dir, &["init", "-q", "-b", "main"])?;
    for file in ["a", "b", "c"] {
        std::fs::write(dir.join(file), format!("{file}\n")).map_err(|e| e.to_string())?;
    }
    sh(&dir, &["add", "-A"])?;
    sh(
        &dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "one",
        ],
    )?;
    let canon = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    Ok((dir, canon))
}

fn trees_for(main: &Path) -> Trees {
    Trees::new(main, &main.join(".git"), "s-1")
}

const KID: AgentId = AgentId(1);

#[test]
fn a_tree_is_made_under_the_git_directory_and_never_in_the_checkout() -> TestResult {
    let (_dir, main) = repo("made")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    assert!(
        root.starts_with(main.join(".git/writfold/trees")),
        "{root:?}"
    );
    assert!(root.join("a").is_file());
    assert_eq!(trees.root(AgentId(9), &main)?, main);
    let list = sh(&main, &["worktree", "list"])?;
    assert!(list.contains("writfold/trees"), "{list}");
    Ok(())
}

#[test]
fn what_a_child_wrote_is_sealed_and_adopted_once_into_the_parents_tree() -> TestResult {
    let (_dir, main) = repo("take")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    std::fs::write(root.join("a"), "changed\n").map_err(|e| e.to_string())?;
    std::fs::write(root.join("new"), "made\n").map_err(|e| e.to_string())?;
    let note = trees.seal(KID);
    assert!(note.starts_with("# tree=own base="), "{note}");
    assert!(note.contains("changed=2: a, new"), "{note}");
    assert_eq!(
        std::fs::read_to_string(main.join("a")).map_err(|e| e.to_string())?,
        "a\n"
    );
    let paths = trees.take(KID, &main)?;
    assert_eq!(paths, ["a", "new"]);
    assert_eq!(
        std::fs::read_to_string(main.join("a")).map_err(|e| e.to_string())?,
        "changed\n"
    );
    assert_eq!(
        std::fs::read_to_string(main.join("new")).map_err(|e| e.to_string())?,
        "made\n"
    );
    let again = trees.take(KID, &main);
    assert!(again.is_err_and(|why| why.contains("adopted already")));
    assert!(!root.exists(), "the tree outlived its adoption");
    Ok(())
}

#[test]
fn a_path_changed_in_the_parents_tree_since_the_base_is_never_merged() -> TestResult {
    let (_dir, main) = repo("conflict")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    std::fs::write(root.join("a"), "kid\n").map_err(|e| e.to_string())?;
    std::fs::write(root.join("b"), "kid\n").map_err(|e| e.to_string())?;
    trees.seal(KID);
    // The parent edited `a` meanwhile, uncommitted.
    std::fs::write(main.join("a"), "parent\n").map_err(|e| e.to_string())?;
    let refused = trees.take(KID, &main);
    assert!(refused.is_err_and(|why| why.contains("never merges")));
    assert_eq!(
        std::fs::read_to_string(main.join("a")).map_err(|e| e.to_string())?,
        "parent\n"
    );
    assert_eq!(
        std::fs::read_to_string(main.join("b")).map_err(|e| e.to_string())?,
        "b\n"
    );
    Ok(())
}

#[test]
fn a_file_the_parent_made_at_the_same_path_is_a_conflict_too() -> TestResult {
    let (_dir, main) = repo("created")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    std::fs::write(root.join("new"), "kid\n").map_err(|e| e.to_string())?;
    trees.seal(KID);
    std::fs::write(main.join("new"), "parent\n").map_err(|e| e.to_string())?;
    assert!(trees.take(KID, &main).is_err());
    assert_eq!(
        std::fs::read_to_string(main.join("new")).map_err(|e| e.to_string())?,
        "parent\n"
    );
    Ok(())
}

#[test]
fn a_base_that_is_no_longer_an_ancestor_changes_nothing() -> TestResult {
    let (_dir, main) = repo("moved")?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    std::fs::write(root.join("c"), "kid\n").map_err(|e| e.to_string())?;
    trees.seal(KID);
    sh(&main, &["checkout", "-q", "--orphan", "other"])?;
    sh(&main, &["rm", "-rfq", "."])?;
    std::fs::write(main.join("z"), "z\n").map_err(|e| e.to_string())?;
    sh(&main, &["add", "-A"])?;
    sh(
        &main,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "unrelated",
        ],
    )?;
    let refused = trees.take(KID, &main);
    assert!(refused.is_err_and(|why| why.contains("not an ancestor")));
    assert!(!main.join("c").exists());
    Ok(())
}

#[test]
fn a_child_that_changed_nothing_has_nothing_to_adopt_and_the_trees_go_with_the_session()
-> TestResult {
    let (_dir, main) = repo("nothing")?;
    let root = {
        let trees = trees_for(&main);
        trees.grow(KID, 1);
        let root = trees.root(KID, &main)?;
        assert!(trees.seal(KID).contains("commit=none"));
        assert!(
            trees
                .take(KID, &main)
                .is_err_and(|why| why.contains("nothing to adopt"))
        );
        assert!(root.exists());
        root
    };
    assert!(
        !root.exists(),
        "the session ended and its tree is still there"
    );
    Ok(())
}

#[test]
fn a_tree_that_cannot_be_made_refuses_the_childs_calls_with_the_reason() -> TestResult {
    let dir = Dir::new("trees-norepo").map_err(|e| e.to_string())?;
    let trees = Trees::new(&dir, &dir.join(".git"), "s-2");
    trees.grow(KID, 1);
    let why = trees.root(KID, &dir).err().ok_or("a root was given")?;
    assert!(why.contains("could not be made"), "{why}");
    assert_eq!(trees.seal(KID), "");
    Ok(())
}

fn status(main: &Path) -> Result<(String, String, String), String> {
    Ok((
        sh(main, &["rev-parse", "HEAD"])?,
        sh(main, &["status", "--porcelain=v1", "--untracked-files=all"])?,
        sh(main, &["diff", "--cached", "--stat"])?,
    ))
}

#[test]
fn a_child_begins_from_the_parents_uncommitted_tree_and_adoption_applies_onto_it() -> TestResult {
    let (_dir, main) = repo("snap")?;
    let write =
        |name: &str, text: &str| std::fs::write(main.join(name), text).map_err(|e| e.to_string());
    write("a", "a\nparent's uncommitted line\n")?;
    write("new.txt", "made by the parent\n")?;
    sh(&main, &["add", "b"])?; // nothing staged: the index must stay as it is
    write("b", "b\nstaged then changed\n")?;
    sh(&main, &["add", "b"])?;
    let before = status(&main)?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    assert_eq!(
        status(&main)?,
        before,
        "the snapshot moved HEAD or the index"
    );
    let root = trees.root(KID, &main)?;
    let read = |name: &str| std::fs::read_to_string(root.join(name)).map_err(|e| e.to_string());
    assert_eq!(read("a")?, "a\nparent's uncommitted line\n");
    assert_eq!(read("new.txt")?, "made by the parent\n");
    assert_eq!(read("b")?, "b\nstaged then changed\n");
    std::fs::write(
        root.join("a"),
        "a\nparent's uncommitted line\nthe child's line\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(root.join("c"), "c changed\n").map_err(|e| e.to_string())?;
    let line = trees.seal(KID);
    let head = sh(&main, &["rev-parse", "HEAD"])?;
    assert!(
        !line.contains(&format!("base={}", short(&head))),
        "the base is the snapshot, not HEAD: {line}"
    );
    assert!(line.contains("changed=2: a, c"), "{line}");
    let paths = trees.take(KID, &main)?;
    assert_eq!(paths, ["a", "c"]);
    let a = std::fs::read_to_string(main.join("a")).map_err(|e| e.to_string())?;
    assert_eq!(a, "a\nparent's uncommitted line\nthe child's line\n");
    assert_eq!(
        std::fs::read_to_string(main.join("c")).map_err(|e| e.to_string())?,
        "c changed\n"
    );
    assert_eq!(
        std::fs::read_to_string(main.join("new.txt")).map_err(|e| e.to_string())?,
        "made by the parent\n"
    );
    assert_eq!(
        sh(&main, &["rev-parse", "HEAD"])?,
        head,
        "adopt never commits"
    );
    Ok(())
}

#[test]
fn a_path_the_parent_changed_again_after_the_snapshot_is_a_conflict() -> TestResult {
    let (_dir, main) = repo("snap-moved")?;
    std::fs::write(main.join("a"), "a\nuncommitted\n").map_err(|e| e.to_string())?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    std::fs::write(root.join("a"), "a\nuncommitted\nchild\n").map_err(|e| e.to_string())?;
    trees.seal(KID);
    std::fs::write(main.join("a"), "a\nuncommitted\nand more\n").map_err(|e| e.to_string())?;
    let why = trees.take(KID, &main).err().ok_or("it was adopted")?;
    assert!(why.contains("never merges"), "{why}");
    assert_eq!(
        std::fs::read_to_string(main.join("a")).map_err(|e| e.to_string())?,
        "a\nuncommitted\nand more\n"
    );
    Ok(())
}

#[test]
fn a_snapshot_and_a_seal_look_into_no_submodule_and_say_what_they_left() -> TestResult {
    let (_dir, main) = repo("submodule")?;
    let why = |e: std::io::Error| e.to_string();
    let sub = main.join("sub");
    std::fs::create_dir(&sub).map_err(why)?;
    sh(&sub, &["init", "-q"])?;
    std::fs::write(sub.join("f"), "a\n").map_err(why)?;
    sh(&sub, &["add", "f"])?;
    sh(&sub, &["commit", "-qm", "s"])?;
    let modules = "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n";
    std::fs::write(main.join(".gitmodules"), modules).map_err(why)?;
    sh(&main, &["add", ".gitmodules", "sub"])?;
    sh(&main, &["commit", "-qm", "sub"])?;
    let mark = main.join(".git/mark");
    let filter = format!("sh -c 'echo ran >> {}; cat'", mark.display());
    sh(&sub, &["config", "filter.marks.clean", &filter])?;
    std::fs::write(sub.join(".git/info/attributes"), "* filter=marks\n").map_err(why)?;
    std::fs::File::options()
        .write(true)
        .open(sub.join("f"))
        .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
        .map_err(why)?;
    let trees = trees_for(&main);
    trees.grow(KID, 1);
    let root = trees.root(KID, &main)?;
    // The child's own tree gets a checkout of its own at the recorded commit.
    let kids = root.join("sub");
    let from = sub.display().to_string();
    let to = kids.display().to_string();
    let copy = format!("rm -rf '{to}' && cp -a '{from}' '{to}'");
    let done = writfold_runtime::testdir::command("sh")
        .args(["-c", &copy])
        .status()
        .map_err(why)?;
    assert!(done.success());
    std::fs::write(root.join("c"), "kid\n").map_err(why)?;
    let line = trees.seal(KID);
    assert!(!mark.exists());
    assert!(line.contains("changed=1: c"), "{line}");
    let made = "\n# left out when the tree was made: \"sub\"";
    assert!(line.contains(made), "{line}");
    assert!(line.contains("out of the commit: \"sub\""), "{line}");
    Ok(())
}

/// A repository at `at` with a file `work`, committed when asked.
fn inner(at: &Path, committed: bool) -> TestResult {
    let why = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(at).map_err(why)?;
    sh(at, &["init", "-q"])?;
    std::fs::write(at.join("work"), "kept\n").map_err(why)?;
    if committed {
        sh(at, &["add", "work"])?;
        sh(at, &["commit", "-qm", "w"])?;
    }
    Ok(())
}

#[test]
fn a_new_repository_of_the_parent_is_said_as_the_tree_is_made() -> TestResult {
    let (_dir, main) = repo("new-above")?;
    inner(&main.join("held"), true)?;
    inner(&main.join("bare"), false)?;
    let trees = trees_for(&main);
    let said = trees.grow(KID, 1).operator.unwrap_or_default();
    assert!(said.ends_with(": \"bare\", \"held\""), "{said}");
    let root = trees.root(KID, &main)?;
    assert!(!root.join("held").exists() && !root.join("bare").exists());
    let line = trees.seal(KID);
    assert!(line.contains("commit=none"), "{line}");
    assert!(line.ends_with("made: \"bare\", \"held\""), "{line}");
    assert!(main.join("held/work").is_file() && main.join("bare/work").is_file());
    Ok(())
}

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
            let left = format!("left out of the commit: \"{name}\"; the tree is kept");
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
        assert!(line.contains("\"sub\"; the tree is kept"), "{line}");
        root
    };
    assert!(root.join("sub/made").is_file());
    Ok(())
}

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
        assert_eq!(trees.kept_under(), Some(main.join(".git/writfold/trees")));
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
