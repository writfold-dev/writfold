//! No Git directory made where the session can write is used by the host:
//! one made by `git init` in the sandbox names programs of its own in its
//! configuration.
use std::path::{Path, PathBuf};
use writfold_runtime::contain::sandbox::{self, Folders, Spec, Tools};
use writfold_runtime::git::host;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

mod undated;

struct Place {
    _held: Dir,
    tree: PathBuf,
    kb: PathBuf,
    mark: PathBuf,
}

fn text(why: impl std::fmt::Display) -> String {
    why.to_string()
}

fn plain(dir: &Path, args: &[&str]) -> TestResult {
    let done = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(text)?;
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

fn place(name: &str) -> Result<Place, String> {
    let held = Dir::new(&format!("hostgit-{name}")).map_err(text)?;
    let top = std::fs::canonicalize(&held).map_err(text)?;
    let (tree, kb) = (top.join("tree"), top.join("kb"));
    std::fs::create_dir_all(&tree).map_err(text)?;
    std::fs::create_dir_all(&kb).map_err(text)?;
    plain(&kb, &["init", "-q"])?;
    Ok(Place {
        mark: top.join("ran"),
        _held: held,
        tree,
        kb,
    })
}

/// What a session does before anything of it runs.
fn session(place: &Place, cwd: &Path, earlier: bool) -> TestResult {
    let record = place.kb.join(".git/writfold/host-git/s");
    host::open(Some(&record), &[&place.kb, cwd], earlier).map_err(text)
}

/// Run `script` with no sandbox: what an earlier part of a session left.
fn contained_unfenced(place: &Place, script: &str) -> TestResult {
    let done = std::process::Command::new("sh")
        .args(["-ec", script])
        .current_dir(&place.tree)
        .output()
        .map_err(text)?;
    if done.status.success() {
        Ok(())
    } else {
        Err(format!("the script failed: {script}"))
    }
}

/// Run `script` as a contained command that may write the tree. Where there
/// is no sandbox, as in the unit gate's container, it runs as it is: it leaves
/// the same files, and what the host then does with them is what is tested.
fn contained(place: &Place, script: &str) -> TestResult {
    if !sandbox::available() {
        let _writing = host::writing(std::slice::from_ref(&place.tree));
        return contained_unfenced(place, script);
    }
    let argv = ["sh".to_owned(), "-ec".to_owned(), script.to_owned()];
    let (more, tools) = (Folders::default(), Tools::default());
    let _writing = host::writing(std::slice::from_ref(&place.tree));
    let done = host::sandboxed(&Spec {
        tree: &place.tree,
        kb: &place.kb,
        write: true,
        network: false,
        more: &more,
        outputs: &[],
        tools: &tools,
        cwd: &place.tree,
        env: &[],
        argv: &argv,
    })
    .output()
    .map_err(text)?;
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

/// A repository whose clean filter leaves a mark, with a file Git has to
/// read again to know whether it changed.
fn planted(mark: &Path) -> String {
    format!(
        "git init -q; git config user.name t; git config user.email t@example.invalid
         printf 'a\\n' > f; git add f; git commit -qm one
         git config filter.x.clean '/usr/bin/touch {}; /bin/cat'
         printf '* filter=x\\n' > .gitattributes; printf 'b\\n' > f",
        mark.display()
    )
}

/// Run `call` and say whether the planted program ran.
fn ran(place: &Place, call: impl FnOnce()) -> bool {
    std::fs::remove_file(&place.mark).ok();
    call();
    place.mark.exists()
}

fn calls(place: &Place) -> Vec<(&'static str, bool)> {
    let (tree, kb) = (place.tree.as_path(), place.kb.as_path());
    let status = ran(place, || {
        if let Ok(git) = crate::live::tree::command(tree) {
            crate::live::tree::read(git, std::time::Duration::from_secs(10));
        }
    });
    let diff = ran(place, || drop(crate::look::diff(tree)));
    let folders = ran(place, || drop(crate::tools::ignored_folders(tree, kb)));
    let rows = ran(place, || drop(crate::tools::ignored_rows(tree)));
    let branch = ran(place, || {
        drop(crate::start::branch(tree));
        drop(crate::start::head(tree));
    });
    let pinned = ran(place, || drop(crate::tools::pinned_at(tree, "f")));
    let child = ran(place, || {
        let trees = crate::trees::Trees::new(tree, &kb.join(".git"), "s");
        trees.grow(writfold_harness::id::AgentId(1), 1);
        drop(trees.seal(writfold_harness::id::AgentId(1)));
    });
    let report = ran(place, || {
        drop(writfold_kb::guard::after::tree::take(&[tree.to_path_buf()]));
    });
    let hashed = ran(place, || {
        hash(tree);
    });
    vec![
        ("status line", status),
        ("/diff", diff),
        ("ignored folders", folders),
        ("ignored rows", rows),
        ("branch and head", branch),
        ("read's pin", pinned),
        ("a child's tree", child),
        ("kb status after a call", report),
        ("kb blob hash", hashed),
    ]
}

/// The KB's blob hash of a work-tree file, filters applied.
fn hash(tree: &Path) -> Option<()> {
    let tool = writfold_kb::workspace::GitTool::locate().ok()?;
    let git = tool.admit().ok()?;
    let repo = writfold_kb::workspace::find_repo(tree).ok()??;
    let budgets = writfold_kb::workspace::budgets().ok()?;
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    writfold_runtime::git::edit_hash_bytes(
        &git,
        &repo.git_dir,
        &repo.work_tree,
        "f",
        b"b\n",
        budgets,
        &cancelled,
    )
    .ok()?;
    Some(())
}

fn none_ran(place: &Place) -> TestResult {
    let all = calls(place);
    match all.iter().any(|(_, ran)| *ran) {
        true => Err(format!("the planted program ran: {all:?}")),
        false => Ok(()),
    }
}

/// A session in a folder with no repository, where a command then makes one.
#[test]
fn a_repository_made_in_the_session_runs_nothing_on_the_host() -> TestResult {
    let place = place("made")?;
    session(&place, &place.tree, false)?;
    contained(&place, &planted(&place.mark))?;
    assert!(!place.mark.exists(), "the sandbox saw the marker's folder");
    none_ran(&place)?;
    let why = host::refused(&place.tree).unwrap_or_default();
    assert!(why.contains("made its repository"), "{why}");
    // A resumed session and another one in this process trust no more.
    session(&place, &place.tree, true)?;
    none_ran(&place)?;
    session(&place, &place.tree, false)?;
    none_ran(&place)
}

#[test]
fn a_session_that_ran_without_a_record_trusts_nothing_there() -> TestResult {
    let place = place("unrecorded")?;
    contained_unfenced(&place, &planted(&place.mark))?;
    session(&place, &place.tree, true)?;
    none_ran(&place)
}

/// Git would stop at a repository below the one the session began in, at a
/// folder laid out as one, and at a `.git` file that names one.
#[test]
fn a_repository_below_the_sessions_own_is_not_used() -> TestResult {
    for (name, then) in [
        ("init", ""),
        (
            "bare",
            "git config core.bare false; git config core.worktree \"$PWD\"; cp -r .git/. .; rm -rf .git",
        ),
        ("file", "mv .git ../made; echo 'gitdir: ../made' > .git"),
    ] {
        let place = place(&format!("below-{name}"))?;
        plain(&place.tree, &["init", "-q"])?;
        let sub = place.tree.join("sub");
        std::fs::create_dir(&sub).map_err(text)?;
        session(&place, &sub, false)?;
        let script = format!("cd sub; {}\n{then}", planted(&place.mark));
        contained(&place, &script)?;
        let inside = Place {
            _held: Dir::new("hostgit-unused").map_err(text)?,
            tree: sub,
            kb: place.kb.clone(),
            mark: place.mark.clone(),
        };
        none_ran(&inside).map_err(|why| format!("{name}: {why}"))?;
    }
    Ok(())
}

/// A submodule's `.git` is in the tree, so a command can put its own there.
#[test]
fn git_is_not_run_inside_a_submodule() -> TestResult {
    let place = place("submodule")?;
    let sub = place.tree.join("sub");
    std::fs::create_dir(&sub).map_err(text)?;
    plain(&sub, &["init", "-q"])?;
    plain(&sub, &["commit", "-q", "--allow-empty", "-m", "one"])?;
    plain(&place.tree, &["init", "-q"])?;
    plain(&place.tree, &["add", "sub"])?;
    plain(&place.tree, &["commit", "-q", "-m", "one"])?;
    session(&place, &place.tree, false)?;
    let script = format!("rm -rf sub; mkdir sub; cd sub; {}", planted(&place.mark));
    contained(&place, &script)?;
    none_ran(&place)
}

#[test]
fn a_repository_that_was_there_is_used_as_before() -> TestResult {
    let place = place("kept")?;
    plain(&place.tree, &["init", "-q"])?;
    std::fs::write(place.tree.join("f"), "a\n").map_err(text)?;
    plain(&place.tree, &["add", "f"])?;
    plain(&place.tree, &["commit", "-q", "-m", "one"])?;
    session(&place, &place.tree, false)?;
    contained(&place, "printf 'b\\n' > f")?;
    session(&place, &place.tree, true)?;
    assert_eq!(host::refused(&place.tree), None);
    assert!(crate::start::branch(&place.tree).is_some());
    assert_eq!(crate::look::diff(&place.tree)?.name, "diff");
    // A worktree the host makes of it is its own, and is used too.
    let trees = crate::trees::Trees::new(&place.tree, &place.kb.join(".git"), "s");
    trees.grow(writfold_harness::id::AgentId(1), 1);
    let child = trees.root(writfold_harness::id::AgentId(1), &place.tree)?;
    host::fence(&child, true);
    assert_ne!(child, place.tree);
    assert!(crate::start::head(&child).0.is_some());
    Ok(())
}

/// A folder an approved call may write has a writable `.git`, so a
/// repository there is not one the host runs Git in.
#[test]
fn a_repository_in_an_approved_write_folder_is_not_used() -> TestResult {
    let place = place("approved")?;
    let other = place.tree.with_file_name("other");
    std::fs::create_dir(&other).map_err(text)?;
    plain(&other, &["init", "-q"])?;
    host::fence(&other, false);
    assert!(host::refused(&other).is_some());
    Ok(())
}

/// What an outside run makes is not trusted while a contained command could
/// write the same place, nor where the sandbox leaves `.git` writable.
#[test]
fn an_overlap_or_an_unprotected_place_is_not_adopted() -> TestResult {
    let during = place("overlap")?;
    session(&during, &during.tree, false)?;
    let outside = host::outside();
    let writing = host::writing(std::slice::from_ref(&during.tree));
    plain(&during.tree, &["init", "-q"])?;
    drop((writing, outside));
    assert!(host::refused(&during.tree).is_some());

    let held = place("held")?;
    session(&held, &held.tree, false)?;
    let writing = host::writing(std::slice::from_ref(&held.tree));
    let outside = host::outside();
    drop(writing);
    plain(&held.tree, &["init", "-q"])?;
    drop(outside);
    assert!(host::refused(&held.tree).is_some());

    let approved = place("unprotected")?;
    host::fence(&approved.tree, false);
    let outside = host::outside();
    plain(&approved.tree, &["init", "-q"])?;
    drop(outside);
    let why = host::refused(&approved.tree).ok_or("trusted")?;
    assert!(why.contains("approved commands may write"), "{why}");
    Ok(())
}

#[test]
fn a_session_with_no_record_keeps_an_ordinary_repository() -> TestResult {
    let place = place("ordinary")?;
    plain(&place.tree, &["init", "-q", "-b", "main"])?;
    plain(&place.tree, &["commit", "-q", "--allow-empty", "-m", "one"])?;
    for (key, value) in [
        ("remote.origin.url", "git@example.invalid:o/r.git"),
        ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
        ("branch.main.remote", "origin"),
        ("branch.main.merge", "refs/heads/main"),
        ("user.name", "t"),
    ] {
        plain(&place.tree, &["config", key, value])?;
    }
    session(&place, &place.tree, true)?;
    assert_eq!(host::refused(&place.tree), None);
    // Recorded, so it is the same at the next resume.
    session(&place, &place.tree, true)?;
    assert_eq!(host::refused(&place.tree), None);
    // A linked worktree of it, as Git makes one, is ordinary too.
    let side = place.tree.with_file_name("side");
    plain(&place.tree, &["worktree", "add", "-q", "../side"])?;
    session(&place, &side, true)?;
    assert_eq!(host::refused(&side), None);
    Ok(())
}

#[test]
fn a_session_with_no_record_is_told_why() -> TestResult {
    for (name, key, value) in [
        ("key", "core.sshCommand", "true"),
        ("include", "include.path", "../x"),
        ("worktree", "extensions.worktreeConfig", "true"),
    ] {
        let place = place(&format!("old-{name}"))?;
        plain(&place.tree, &["init", "-q"])?;
        plain(&place.tree, &["config", key, value])?;
        if name == "worktree" {
            plain(
                &place.tree,
                &["config", "--worktree", "filter.x.clean", "true"],
            )?;
        }
        refused_as_unrecorded(&place).map_err(|why| format!("{name}: {why}"))?;
    }
    // A worktree's own configuration, though nothing says Git reads it.
    let place = place("old-own")?;
    plain(&place.tree, &["init", "-q"])?;
    std::fs::write(
        place.tree.join(".git/config.worktree"),
        "[filter \"x\"]\n\tclean = true\n",
    )
    .map_err(text)?;
    refused_as_unrecorded(&place)
}

fn refused_as_unrecorded(place: &Place) -> TestResult {
    session(place, &place.tree, true)?;
    let why = host::refused(&place.tree).ok_or("trusted")?;
    match why.contains("kept no record") {
        true => Ok(()),
        false => Err(why),
    }
}

/// The status line and `read`'s pin run no program from the work tree, even
/// in a repository that was there.
#[test]
fn a_filter_in_the_tree_is_not_run_by_a_status() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let place = place("intree")?;
    let script = place.tree.join("clean.sh");
    let body = format!(
        "#!/bin/sh\n/usr/bin/touch {}\n/bin/cat\n",
        place.mark.display()
    );
    std::fs::write(&script, body).map_err(text)?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).map_err(text)?;
    plain(&place.tree, &["init", "-q"])?;
    std::fs::write(place.tree.join("f"), "a\n").map_err(text)?;
    plain(&place.tree, &["add", "f"])?;
    plain(&place.tree, &["commit", "-q", "-m", "one"])?;
    plain(&place.tree, &["config", "filter.x.clean", "./clean.sh"])?;
    std::fs::write(place.tree.join(".gitattributes"), "f filter=x\n").map_err(text)?;
    std::fs::write(place.tree.join("f"), "b\n").map_err(text)?;
    session(&place, &place.tree, false)?;
    assert!(!host::reads_safely(&place.tree));
    assert!(!ran(&place, || drop(crate::tools::pinned_at(
        &place.tree,
        "f"
    ))));
    Ok(())
}
