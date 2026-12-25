//! What a look through a work folder finds.
use super::*;
use writfold_core::native::run::Landed;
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

fn repository(at: &Path, args: &[&str]) -> TestResult {
    let done = std::process::Command::new("git")
        .args(["init", "-q"])
        .args(args)
        .arg(at)
        .output()?;
    done.status.success().then_some(()).ok_or("git init".into())
}

fn kept(tree: &Path, session: &Mutex<Kept>) -> Vec<PathBuf> {
    let held = inventory::take(tree, &tree.join("kb"));
    let mut more = Folders::default();
    protect(&mut more, tree, &held, session);
    more.keep
}

#[test]
fn a_bare_repository_and_a_named_git_directory_are_kept() -> TestResult {
    let dir = Dir::new("repos-bare")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("fixtures/bare.git"), &["--bare"])?;
    std::fs::create_dir_all(tree.join("store"))?;
    let apart = format!("--separate-git-dir={}", tree.join("store/lib").display());
    repository(&tree.join("lib"), &[&apart])?;
    let found = kept(&tree, &Default::default());
    for at in ["fixtures/bare.git", "lib/.git", "store/lib"] {
        assert!(found.contains(&tree.join(at)), "{at}: {found:?}");
    }
    // A change there is told as one in the tree's own `.git` is.
    for at in ["fixtures/bare.git/config", "store/lib/hooks/pre-commit"] {
        let said = crate::tools::landed(Path::new(at), &tree, &tree.join("kb"));
        assert_eq!(said, Landed::Reserved, "{at}");
    }
    Ok(())
}

#[test]
fn what_was_kept_stays_kept_in_the_session_while_it_exists() -> TestResult {
    let dir = Dir::new("repos-session")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("lib/one"), &[])?;
    let session = Mutex::default();
    let one = tree.join("lib/one/.git");
    assert!(kept(&tree, &session).contains(&one));
    std::fs::write(tree.join(".gitignore"), "lib/\n")?;
    assert!(kept(&tree, &session).contains(&one));
    assert!(!kept(&tree, &Default::default()).contains(&one));
    std::fs::remove_dir_all(tree.join("lib"))?;
    assert!(kept(&tree, &session).is_empty());
    Ok(())
}

#[test]
fn a_tree_past_the_inventorys_limit_is_looked_through_by_its_own_walk() -> TestResult {
    let dir = Dir::new("repos-walk")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("a/b/c"), &[])?;
    repository(&tree.join("z.git"), &["--bare"])?;
    let mut held = inventory::take(&tree, &tree.join("kb"));
    held.complete = false;
    held.entries.clear();
    let (found, cut) = walked(&tree, &|from| held.ignores(from), WALK);
    let mut found: Vec<PathBuf> = kept_for(&tree, found).into_iter().collect();
    found.sort();
    assert_eq!(found, [tree.join("a/b/c/.git"), tree.join("z.git")]);
    assert!(!cut);
    assert!(walked(&tree, &|from| held.ignores(from), 2).1);
    Ok(())
}

#[test]
fn a_command_that_would_keep_too_many_is_refused_by_name() {
    let many = vec![PathBuf::from("/a"); MOST_KEPT + 1];
    assert!(too_many(&many).is_some_and(|why| why.contains("repositories")));
    assert!(too_many(&many[1..]).is_none());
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
    let watched = protect(&mut more, &tree, &held, &Default::default());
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

#[test]
fn a_git_file_or_link_that_leads_to_no_git_directory_holds_nothing_else() -> TestResult {
    let dir = Dir::new("repos-wrong")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    for name in ["a", "b", "c"] {
        std::fs::create_dir_all(tree.join(name))?;
    }
    std::fs::write(tree.join("a/.git"), "gitdir: ..\n")?;
    std::os::unix::fs::symlink("..", tree.join("b/.git"))?;
    std::fs::write(tree.join("c/.git"), "gitdir: ../a\n")?;
    let found = kept(&tree, &Default::default());
    assert_eq!(found, [tree.join("a/.git"), tree.join("c/.git")]);
    Ok(())
}

#[test]
fn a_git_file_keeps_the_directory_it_names_and_the_one_that_shares() -> TestResult {
    let dir = Dir::new("repos-common")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("store/shared.git"), &["--bare"])?;
    let own = tree.join("store/own");
    std::fs::create_dir_all(&own)?;
    std::fs::write(own.join("HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(own.join("commondir"), "../shared.git\n")?;
    std::fs::create_dir_all(tree.join("lib"))?;
    std::fs::write(tree.join("lib/.git"), "gitdir: ../store/own\n")?;
    let found = kept_for(&tree, vec![tree.join("lib/.git")]);
    let expected = ["lib/.git", "store/own", "store/shared.git"].map(|at| tree.join(at));
    assert_eq!(found.into_iter().collect::<Vec<_>>(), expected);
    Ok(())
}

#[test]
fn what_was_there_at_the_start_stays_kept_over_a_later_ignore_rule() -> TestResult {
    let dir = Dir::new("repos-start")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("lib/one"), &[])?;
    let session = Session::default();
    remember(&tree, &tree.join("kb"), &session);
    // As the write tool would, before any command ran: no tool runs before
    // the look is done.
    settled(&session, &mut |_| {});
    std::fs::write(tree.join(".gitignore"), "lib/\n")?;
    assert!(kept(&tree, &session).contains(&tree.join("lib/one/.git")));
    Ok(())
}

#[test]
fn a_rename_that_failed_is_told_in_any_tools_words() -> TestResult {
    let dir = Dir::new("repos-words")?;
    let tree = &std::fs::canonicalize(&dir)?;
    std::fs::create_dir_all(tree.join("lib/vendor/.git"))?;
    let kept = [tree.join("lib/vendor/.git")];
    for said in [
        "mv: cannot move 'lib' to 'x': Device or resource busy",
        "Error: EXDEV: cross-device link not permitted, rename 'lib/a'",
        "Error: EBUSY: resource busy or locked, rmdir 'lib'",
        "rename lib x: invalid cross-device link",
    ] {
        let mut text = said.to_owned();
        note(true, tree, (&kept, false), &mut text);
        assert!(text.contains("note: lib holds a repository"), "{text}");
    }
    let mut text = "Device or resource busy".to_owned();
    note(true, tree, (&kept, false), &mut text);
    assert!(
        text.contains("note: if a rename or a link went into or out of lib, lib/vendor:"),
        "{text}"
    );
    Ok(())
}

#[test]
fn with_no_list_of_what_is_ignored_nothing_is_taken_and_it_is_said_once() -> TestResult {
    let dir = Dir::new("repos-unlisted")?;
    let tree = std::fs::canonicalize(&dir)?;
    repository(&tree, &[])?;
    repository(&tree.join("lib/one"), &[])?;
    std::fs::write(tree.join(".git/config"), "[core\n")?;
    let session = Session::default();
    remember(&tree, &tree.join("kb"), &session);
    let mut said = Vec::new();
    for _ in 0..2 {
        settled(&session, &mut |line| said.push(line.to_owned()));
    }
    assert!(session.lock().is_ok_and(|kept| kept.paths.is_empty()));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("did not list what it ignores"), "{said:?}");
    Ok(())
}

#[test]
fn a_wait_of_more_than_a_second_is_said() {
    let session = Session::default();
    let held = Arc::clone(&session);
    let (taken, has) = std::sync::mpsc::channel();
    let look = std::thread::spawn(move || {
        let guard = held.lock();
        taken.send(()).ok();
        std::thread::sleep(QUIET + Duration::from_millis(200));
        drop(guard);
    });
    has.recv().ok();
    let mut said = Vec::new();
    settled(&session, &mut |line| said.push(line.to_owned()));
    assert!(
        said.concat().starts_with("waiting for the look"),
        "{said:?}"
    );
    look.join().ok();
}
