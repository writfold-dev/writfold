//! No Git start of Writfold's looks into a submodule.
use super::{At, Does, Env, Git, GitCommand, Programs, host_git, start};
use crate::testdir::{self, Dir};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run(at: &Path, args: &[&str]) -> TestResult<String> {
    let done = testdir::command("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(at)
        .output()?;
    match done.status.success() {
        true => Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned()),
        false => Err(format!("git {args:?}: {}", String::from_utf8_lossy(&done.stderr)).into()),
    }
}

/// A repository with the submodule `sub`, which a plain status looks into,
/// and a filter in `sub` that marks each time.
struct Planted {
    dir: Dir,
    tree: PathBuf,
}

impl Planted {
    fn new(name: &str) -> TestResult<Planted> {
        let dir = Dir::new(&format!("gitlink-{name}"))?;
        let tree = dir.join("tree");
        let sub = tree.join("sub");
        std::fs::create_dir_all(&sub)?;
        run(&tree, &["init", "-q", "-b", "main"])?;
        run(&sub, &["init", "-q"])?;
        std::fs::write(sub.join("f"), "a\n")?;
        run(&sub, &["add", "f"])?;
        run(&sub, &["commit", "-qm", "s"])?;
        let modules = "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n";
        std::fs::write(tree.join(".gitmodules"), modules)?;
        std::fs::write(tree.join("top"), "x\n")?;
        run(&tree, &["add", ".gitmodules", "top", "sub"])?;
        run(&tree, &["commit", "-qm", "one"])?;
        run(&tree, &["branch", "other"])?;
        let mark = dir.join("mark");
        let filter = format!("sh -c 'echo ran >> {}; cat'", mark.display());
        run(&sub, &["config", "filter.planted.clean", &filter])?;
        std::fs::write(sub.join(".git/info/attributes"), "* filter=planted\n")?;
        Ok(Planted { dir, tree })
    }

    /// Whether a Git ran in `sub` since the last call.
    fn ran(&self) -> bool {
        std::fs::remove_file(self.dir.join("mark")).is_ok()
    }

    /// Stored data that no longer says `sub/f` is as it was.
    fn disturb(&self) -> TestResult {
        let file = std::fs::File::options()
            .write(true)
            .open(self.tree.join("sub/f"))?;
        file.set_modified(std::time::UNIX_EPOCH)?;
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(self.tree.join("sub/f"), "a\n")?;
        Ok(())
    }

    fn git(&self, does: Does, subcommand: &str, args: &[&str]) -> TestResult<GitCommand> {
        let program = host_git()?;
        let home = self.dir.join("home");
        let vars: Vec<(OsString, OsString)> = vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("HOME".into(), home.into()),
        ];
        let at = At::Folder(&self.tree);
        let mut git = start(
            Git::Found(&program),
            Env::Given(&vars),
            at,
            does,
            subcommand,
        )?;
        git.setting("user.name", "t")
            .setting("user.email", "t@t")
            .args(args);
        Ok(git)
    }

    /// Run it, and say whether a Git ran in `sub`.
    fn looks(&self, does: Does, subcommand: &str, args: &[&str]) -> TestResult<bool> {
        self.disturb()?;
        let _said = self.git(does, subcommand, args)?.output()?;
        Ok(self.ran())
    }
}

#[test]
fn a_caller_may_switch_sparse_checkout_off_and_never_on() -> TestResult {
    let planted = Planted::new("sparse")?;
    let tree = Does::Tree(Programs::Checked);
    let set = |key: &str, value: &str| -> TestResult<bool> {
        let mut git = planted.git(tree, "status", &["--porcelain"])?;
        Ok(git.setting(key, value).output().is_ok())
    };
    assert!(set("core.sparseCheckout", "false")?, "off: a whole tree");
    assert!(!set("core.sparseCheckout", "true")?, "on: files left out");
    assert!(!set("core.sparseCheckoutCone", "false")?, "not in the list");
    Ok(())
}

#[test]
fn no_start_looks_into_a_submodule() -> TestResult {
    let planted = Planted::new("reads")?;
    let tree = Does::Tree(Programs::Checked);
    let writes = Does::Writes(Programs::Checked);
    planted.disturb()?;
    run(&planted.tree, &["status", "--porcelain"])?;
    assert!(
        planted.ran(),
        "a plain status does not look in: the fixture says nothing"
    );
    let mut looked = Vec::new();
    for (does, sub, args) in [
        (tree, "status", &["--porcelain=v2", "-z"][..]),
        (tree, "diff", &[]),
        (tree, "diff", &["--numstat", "HEAD"]),
        (writes, "switch", &["other"]),
        (writes, "checkout", &["main"]),
        // Nothing to commit: Git shows the status.
        (writes, "commit", &["-m", "nothing"]),
        (writes, "add", &["-A"]),
        (writes, "add", &["--", "top"]),
    ] {
        if planted.looks(does, sub, args)? {
            looked.push(format!("{sub} {args:?}"));
        }
    }
    assert_eq!(looked, Vec::<String>::new());
    Ok(())
}

/// The commit the index records for `sub`.
fn recorded(tree: &Path) -> TestResult<String> {
    let line = run(tree, &["ls-files", "-s", "sub"])?;
    Ok(line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned())
}

fn add_all(planted: &Planted) -> TestResult<Vec<String>> {
    let writes = Does::Writes(Programs::Checked);
    planted.disturb()?;
    let mut git = planted.git(writes, "add", &["-A"])?;
    let out = git.output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    match planted.ran() {
        true => Err("the add looked in".into()),
        false => Ok(git.left_out().to_vec()),
    }
}

fn move_on(planted: &Planted) -> TestResult<String> {
    let sub = planted.tree.join("sub");
    run(&sub, &["commit", "-qm", "on", "--allow-empty"])?;
    planted.ran();
    run(&sub, &["rev-parse", "HEAD"])
}

#[test]
fn an_add_says_which_submodules_it_left_out() -> TestResult {
    let planted = Planted::new("adds")?;
    let before = recorded(&planted.tree)?;
    std::fs::write(planted.tree.join("new"), "n\n")?;

    move_on(&planted)?;
    assert_eq!(add_all(&planted)?, ["sub"]);
    assert_eq!(recorded(&planted.tree)?, before);
    let staged = run(&planted.tree, &["diff", "--cached", "--name-only"])?;
    assert_eq!(staged, "new");

    let own = planted.tree.join(".git/modules");
    std::fs::create_dir_all(&own)?;
    std::fs::rename(planted.tree.join("sub/.git"), own.join("sub"))?;
    std::fs::write(
        planted.tree.join("sub/.git"),
        "gitdir: ../.git/modules/sub\n",
    )?;
    let on = run(&planted.tree.join("sub"), &["rev-parse", "HEAD"])?;
    assert_eq!(add_all(&planted)?, [""; 0]);
    assert_eq!(recorded(&planted.tree)?, on);
    Ok(())
}

#[test]
fn an_add_keeps_an_empty_submodule_and_records_one_that_is_gone() -> TestResult {
    let planted = Planted::new("gone")?;
    let before = recorded(&planted.tree)?;
    std::fs::remove_dir_all(planted.tree.join("sub"))?;
    std::fs::create_dir(planted.tree.join("sub"))?;
    let add = |planted: &Planted| -> TestResult {
        let writes = Does::Writes(Programs::Checked);
        let out = planted.git(writes, "add", &["-A"])?.output()?;
        assert!(out.status.success());
        Ok(())
    };
    add(&planted)?;
    assert_eq!(recorded(&planted.tree)?, before);
    std::fs::remove_dir(planted.tree.join("sub"))?;
    add(&planted)?;
    assert_eq!(recorded(&planted.tree)?, "");
    Ok(())
}

#[test]
fn an_add_that_names_a_submodule_is_refused_by_that_name() -> TestResult {
    let planted = Planted::new("named")?;
    let writes = Does::Writes(Programs::Checked);
    for spec in ["sub", ".", "./sub"] {
        let said = planted.git(writes, "add", &["--", spec])?.output();
        let said = said.err().map(|why| why.to_string()).unwrap_or_default();
        assert!(said.starts_with("\"sub\" is a submodule"), "{spec}: {said}");
    }
    assert!(!planted.ran());
    Ok(())
}

/// A filter whose program is a file of the tree: refused with a next step
/// where programs are checked, and run where the caller's authority has
/// nothing contained.
#[test]
fn a_filter_of_the_tree_runs_only_unchecked() -> TestResult {
    let dir = Dir::new("own-filter")?;
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree)?;
    run(&tree, &["init", "-q"])?;
    let mark = dir.join("mark");
    let script = format!("#!/bin/sh\necho ran >> {}\ncat\n", mark.display());
    std::fs::write(tree.join("filter.sh"), script)?;
    std::fs::set_permissions(
        tree.join("filter.sh"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )?;
    run(&tree, &["config", "filter.own.clean", "./filter.sh"])?;
    std::fs::write(tree.join(".gitattributes"), "f filter=own\n")?;
    std::fs::write(tree.join("f"), "x\n")?;
    let add = |programs| -> TestResult<std::process::Output> {
        let mut git = super::operator(&tree, Does::Writes(programs), "add")?;
        Ok(git.args(["--", "f"]).output()?)
    };
    let said = add(Programs::Checked).err().map(|why| why.to_string());
    let said = said.unwrap_or_default();
    assert!(
        said.contains("next: ") && said.contains("/mode open"),
        "{said}"
    );
    assert!(!mark.exists());
    let said = add(Programs::CheckedAfterSandbox).err();
    let said = said.map(|why| why.to_string()).unwrap_or_default();
    assert!(said.contains("ran in the sandbox"), "{said}");
    assert!(!said.contains("/mode open") && !mark.exists(), "{said}");
    assert!(add(Programs::Unchecked)?.status.success());
    assert!(mark.exists());
    Ok(())
}

#[test]
fn a_python_gets_the_safe_path_only_where_programs_are_checked() -> TestResult {
    let dir = Dir::new("safe-path")?;
    run(&dir, &["init", "-q"])?;
    let module = "python3 -m a_module";
    run(&dir, &["config", "filter.py.clean", module])?;
    for (programs, set) in [
        (Programs::Checked, true),
        (Programs::CheckedAfterSandbox, true),
        (Programs::Unchecked, false),
        (Programs::Off, false),
    ] {
        let git = super::operator(&dir, Does::Writes(programs), "add")?;
        let mut envs = git.command.get_envs();
        let found = envs.any(|(name, value)| name == "PYTHONSAFEPATH" && value.is_some());
        assert_eq!(found, set, "{programs:?}");
    }
    Ok(())
}

#[test]
fn an_add_of_the_tree_takes_no_new_repository_and_says_so() -> TestResult {
    let planted = Planted::new("nested")?;
    for (name, committed) in [("held", true), ("bare", false)] {
        let at = planted.tree.join("lib").join(name);
        std::fs::create_dir_all(&at)?;
        run(&at, &["init", "-q"])?;
        std::fs::write(at.join("work"), "kept\n")?;
        if committed {
            run(&at, &["add", "work"])?;
            run(&at, &["commit", "-qm", "w"])?;
        }
    }
    std::fs::write(planted.tree.join("lib/plain"), "p\n")?;
    assert_eq!(add_all(&planted)?, ["sub", "lib/bare", "lib/held"]);
    let staged = run(&planted.tree, &["diff", "--cached", "--name-only"])?;
    assert_eq!(staged, "lib/plain");
    Ok(())
}

#[test]
fn a_repository_made_as_the_add_runs_is_taken_back() -> TestResult {
    let planted = Planted::new("between")?;
    let writes = Does::Writes(Programs::Checked);
    let mut git = planted.git(writes, "add", &["-A"])?;
    let command = git.native()?;
    // After the tree was looked at, before Git reads it.
    let late = planted.tree.join("late");
    std::fs::create_dir(&late)?;
    run(&late, &["init", "-q"])?;
    run(&late, &["commit", "-qm", "w", "--allow-empty"])?;
    assert!(command.output()?.status.success());
    super::submodules::take_back(&mut git)?;
    assert_eq!(git.left_out(), ["sub", "late"]);
    assert_eq!(run(&planted.tree, &["ls-files", "late"])?, "");
    Ok(())
}

#[test]
fn a_submodule_folder_with_files_and_no_git_is_left_out_and_said() -> TestResult {
    let planted = Planted::new("files")?;
    let before = recorded(&planted.tree)?;
    std::fs::remove_dir_all(planted.tree.join("sub/.git"))?;
    assert_eq!(add_all(&planted)?, ["sub"]);
    assert_eq!(recorded(&planted.tree)?, before);
    let staged = run(&planted.tree, &["diff", "--cached", "--name-only"])?;
    assert_eq!(staged, "");
    Ok(())
}
