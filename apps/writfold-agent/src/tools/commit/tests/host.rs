//! What the host's Git may run and leave behind: which `git`, hooks the
//! configuration declares, a repository inside the tree, and a stop.
use super::*;
use std::time::{Duration, Instant};

/// A `git` in `dir` that writes down how it was run, then is the real one.
fn wrapper(fixture: &Fixture, dir: &Path, log: &Path) -> TestResult {
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("git"))
        .find(|file| file.is_file())
        .ok_or("no git")?;
    fixture.script(&dir.join("git"), log)?;
    let text = format!(
        "#!/bin/sh\n{{ echo \"PATH=$PATH\"; env | grep ^GIT_CONFIG_; echo \"$@\"; }} >> '{}'\nexec '{}' \"$@\"\n",
        log.display(),
        real.display()
    );
    std::fs::write(dir.join("git"), text)?;
    Ok(())
}

fn with_path(fixture: &Fixture, first: &[&Path]) -> Result<Commit, Box<dyn std::error::Error>> {
    let mut env = fixture.env();
    let rest = std::env::var_os("PATH").unwrap_or_default();
    let dirs = (first.iter().map(|dir| dir.to_path_buf())).chain(std::env::split_paths(&rest));
    let path = std::env::join_paths(dirs)?;
    for (name, value) in &mut env {
        if name == "PATH" {
            value.clone_from(&path);
        }
    }
    let tree = fixture.root();
    let trees = crate::trees::Trees::default();
    Ok(Commit::with_env(tree.clone(), tree, trees, env))
}

#[test]
fn a_git_the_session_can_write_is_never_run() -> TestResult {
    let fixture = Fixture::new("commit-which")?;
    let marker = fixture.home.join("marker");
    fixture.script(&fixture.root().join("bin/git"), &marker)?;
    fixture.script(&fixture.root().join("git"), &marker)?;
    let good = Dir::new("commit-which-good")?;
    let log = fixture.home.join("log");
    wrapper(&fixture, &good, &log)?;
    fixture.write("a", "two\n")?;
    let inside = fixture.root().join("bin");
    let entries = [
        Path::new(""),
        Path::new("."),
        Path::new("bin"),
        inside.as_path(),
        &good,
    ];
    let tool = with_path(&fixture, &entries)?;
    let call = call(&tool, "Say two", &["a"], None);
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(!marker.exists(), "{}", out.text);
    let said = std::fs::read_to_string(&log)?;
    let path = said.lines().find(|line| line.starts_with("PATH="));
    let path = path.ok_or("Git was not asked for")?;
    let inside = fixture.root().display().to_string();
    assert!(!path.contains(&inside), "{path}");
    assert!(!path.contains("=:") && !path.contains(":.:"), "{path}");

    // A link from outside to a program in the tree is that program.
    let linked = Dir::new("commit-which-link")?;
    std::os::unix::fs::symlink(fixture.root().join("git"), linked.join("git"))?;
    let tool = with_path(&fixture, &[&linked])?;
    let call = self::call(&tool, "Say two", &["a"], None);
    let barred = plan_of(&call)?.barred.clone().unwrap_or_default();
    assert!(barred.contains("the session can write"), "{barred}");
    assert!(!marker.exists(), "{barred}");
    Ok(())
}

#[test]
fn a_hook_the_configuration_declares_is_switched_off_and_named() -> TestResult {
    let fixture = Fixture::new("commit-declared")?;
    let marker = fixture.home.join("marker");
    let program = fixture.home.join("declared.sh");
    fixture.script(&program, &marker)?;
    let at = program.display().to_string();
    fixture.git(&["config", "hook.mark.command", &at])?;
    fixture.git(&["config", "hook.mark.event", "pre-commit"])?;
    fixture.git(&[
        "config",
        "--add",
        "hook.mark.event",
        "reference-transaction",
    ])?;
    fixture.git(&["config", "hook.a.b=c.event", "post-index-change"])?;
    fixture.git(&["config", "hook.a.b=c.command", &at])?;
    // Git 2.54 and newer run these for the fixture's own commands too.
    if marker.exists() {
        std::fs::remove_file(&marker)?;
    }
    let good = Dir::new("commit-declared-git")?;
    let log = fixture.home.join("log");
    wrapper(&fixture, &good, &log)?;
    fixture.write("a", "two\n")?;
    let tool = with_path(&fixture, &[&good])?;
    let call = call(&tool, "Say two", &["a"], Some("topic"));
    let named = &plan_of(&call)?.hooks;
    assert_eq!(named, &["a.b=c (configured)", "mark (configured)"]);
    std::fs::write(&log, "")?;
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(!marker.exists(), "{}", out.text);
    let said = std::fs::read_to_string(&log)?;
    let commit = said
        .split("PATH=")
        .find(|run| run.contains(" commit --allow-empty -q "));
    let commit = commit.ok_or("no commit was run")?;
    for line in [
        "GIT_CONFIG_COUNT=2",
        "GIT_CONFIG_KEY_0=hook.a.b=c.enabled",
        "GIT_CONFIG_VALUE_0=false",
        "GIT_CONFIG_KEY_1=hook.mark.enabled",
        "GIT_CONFIG_VALUE_1=false",
    ] {
        assert!(commit.lines().any(|held| held == line), "{line}: {commit}");
    }
    Ok(())
}

#[test]
fn a_repository_inside_the_tree_runs_nothing_of_its_own() -> TestResult {
    // Not registered, registered and committed, registered and only staged.
    for registered in [0, 1, 2] {
        let fixture = Fixture::new("commit-nested")?;
        let marker = fixture.home.join("marker");
        let inner = fixture.root().join("x");
        std::fs::create_dir_all(&inner)?;
        fixture.git_at(&inner, &["init", "-q", "-b", "main"])?;
        std::fs::write(inner.join("f"), "one\n")?;
        fixture.git_at(&inner, &["add", "f"])?;
        fixture.git_at(&inner, &["commit", "-q", "-m", "inner"])?;
        if registered > 0 {
            fixture.write(
                ".gitmodules",
                "[submodule \"x\"]\npath = x\nurl = ./x\nignore = none\n",
            )?;
            fixture.git(&["add", ".gitmodules", "x"])?;
            if registered == 1 {
                fixture.git(&["commit", "-q", "-m", "a submodule"])?;
            }
        }
        let program = fixture.root().join("x/mark.sh");
        fixture.script(&program, &marker)?;
        let at = program.display().to_string();
        fixture.git_at(&inner, &["config", "core.fsmonitor", &at])?;
        fixture.git_at(&inner, &["config", "filter.mark.clean", &at])?;
        fixture.git_at(&inner, &["config", "filter.mark.process", &at])?;
        std::fs::write(inner.join(".gitattributes"), "f filter=mark\n")?;
        std::fs::write(inner.join("f"), "two\n")?;
        fixture.write("a", "two\n")?;
        let tool = fixture.tool(fixture.root());
        for (paths, branch) in [(&["."][..], Some("topic")), (&["x", "a"], None)] {
            fixture.write("a", &format!("{paths:?}\n"))?;
            let call = call(&tool, "Say two", paths, branch);
            let out = ran(&tool, &call);
            let ran_by = std::fs::read_to_string(&marker).unwrap_or_default();
            assert!(
                !marker.exists(),
                "{registered} {paths:?}: {} {ran_by}",
                out.text
            );
            // A submodule that is named is refused by that name.
            let named = registered > 0 && paths.contains(&"x");
            let status = if named { Status::Error } else { Status::Ok };
            assert_eq!(out.status, status, "{registered} {paths:?}: {}", out.text);
            assert_eq!(
                named,
                out.text.contains("\"x\" is a submodule"),
                "{}",
                out.text
            );
            // A repository that was never a submodule is not made one.
            if registered == 0 {
                let index = fixture.git(&["ls-files", "-s"])?;
                assert!(!index.contains("160000"), "{index}");
            }
        }
    }
    Ok(())
}

#[test]
fn a_stopped_git_leaves_no_lock() -> TestResult {
    let fixture = Fixture::new("commit-slow")?;
    let slow = fixture.home.join("slow.sh");
    let armed = fixture.home.join("armed");
    // Slow only while the index is being written, its lock held.
    fixture.script(&slow, &armed)?;
    std::fs::write(
        &slow,
        format!(
            "#!/bin/sh\nif [ -e '{}' ] && [ -e .git/index.lock ]; then echo held > '{}'; sleep 30; fi\nexec cat\n",
            armed.display(),
            armed.display()
        ),
    )?;
    let at = slow.display().to_string();
    fixture.write_home(
        ".gitconfig",
        &format!(
            "[user]\nname = Op\nemail = op@example.invalid\n[filter \"slow\"]\nclean = {at}\n"
        ),
    )?;
    fixture.write(".gitattributes", "a filter=slow\n")?;
    fixture.write("a", "two\n")?;
    let mut tool = fixture.tool(fixture.root());
    let call = call(&tool, "Say two", &["a"], None);
    tool.bound = Duration::from_secs(2);
    std::fs::write(&armed, "")?;
    let began = Instant::now();
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Error, "{}", out.text);
    assert!(out.text.contains("was stopped"), "{}", out.text);
    assert_eq!(std::fs::read_to_string(&armed)?, "held\n", "{}", out.text);
    assert!(began.elapsed() < Duration::from_secs(20));
    assert!(!fixture.root().join(".git/index.lock").exists());
    Ok(())
}
