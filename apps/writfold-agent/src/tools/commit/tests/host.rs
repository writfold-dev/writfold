//! What the host's Git may run and leave behind: which `git`, hooks the
//! configuration declares, a repository inside the tree, and a stop.
use super::*;
use std::time::{Duration, Instant};
use writfold_core::native::commit::Place;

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
            // A repository that is named is refused, a submodule as one.
            let named = paths.contains(&"x");
            let status = if named { Status::Error } else { Status::Ok };
            assert_eq!(out.status, status, "{registered} {paths:?}: {}", out.text);
            let why = match registered {
                0 => "x is a repository of its own",
                _ => "\"x\" is a submodule",
            };
            assert_eq!(named, out.text.contains(why), "{}", out.text);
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

/// Set for the copy of this test binary that plays the session: where it
/// says which repository and home it made.
const KILLED: &str = "WRITFOLD_TEST_KILLED_COMMIT";

/// The session's part: a commit whose clean filter waits while Git holds
/// its index lock.
fn committing(report: &Path) -> TestResult {
    let fixture = Fixture::new("commit-killed")?;
    let slow = fixture.home.join("slow.sh");
    let armed = fixture.home.join("armed");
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
    let tool = fixture.tool(fixture.root());
    let call = call(&tool, "Say two", &["a"], None);
    std::fs::write(&armed, "")?;
    let made = format!("{}\n{}\n", fixture.root().display(), fixture.home.display());
    std::fs::write(report, made)?;
    let out = ran(&tool, &call);
    Err(format!("the session was to be killed: {}", out.text).into())
}

#[test]
fn a_session_killed_while_git_holds_its_lock_leaves_none() -> TestResult {
    if let Some(report) = std::env::var_os(KILLED) {
        return committing(Path::new(&report));
    }
    let report = writfold_runtime::testdir::Dir::new("commit-killed-report")?;
    let report = report.join("made");
    let name = "a_session_killed_while_git_holds_its_lock_leaves_none";
    let mut session = std::process::Command::new(std::env::current_exe()?)
        .args([&format!("tools::commit::tests::host::{name}"), "--exact"])
        .env(KILLED, &report)
        .stdout(std::process::Stdio::null())
        .spawn()?;
    let made = || {
        let text = std::fs::read_to_string(&report).ok()?;
        let (repo, home) = text.strip_suffix('\n')?.split_once('\n')?;
        Some((PathBuf::from(repo), PathBuf::from(home)))
    };
    let held = |home: &Path| {
        std::fs::read_to_string(home.join("armed")).is_ok_and(|word| word == "held\n")
    };
    let until = Instant::now() + Duration::from_secs(60);
    while !made().is_some_and(|(_, home)| held(&home)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    session.kill()?;
    session.wait()?;
    let (repo, home) = made().ok_or("the session made no repository")?;
    let was_held = held(&home);
    let lock = repo.join(".git/index.lock");
    let until = Instant::now() + Duration::from_secs(10);
    while lock.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let locks: Vec<_> = std::fs::read_dir(repo.join(".git"))?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".lock"))
        .collect();
    std::fs::remove_dir_all(&repo)?;
    std::fs::remove_dir_all(&home)?;
    assert!(was_held, "Git never held its lock");
    assert!(locks.is_empty(), "left behind: {locks:?}");
    Ok(())
}

/// What the host does at `/work DIR` for a folder of the tree.
fn work(tool: &Commit, tree: &Path, named: &str) -> TestResult {
    let at = crate::work::Session {
        tree,
        kb: tree,
        home: None,
        roots: &crate::roots::Roots::default(),
    };
    let ask = crate::work::typed(named, at)?;
    let writfold_harness::event::WorkAsk::Add { path, place, .. } = &ask else {
        return Err("not an add".into());
    };
    assert!(writfold_core::native::approval::workable(*place), "{named}");
    crate::work::used(&ask, tree);
    tool.work.set(std::slice::from_ref(path));
    Ok(())
}

/// A KB that is the tree, as the fixture's is. #1337: `/work DIR` lets the commit tool commit in a repository nested in
/// the tree, one that was there at the session's start and one made since.
#[test]
fn work_on_a_nested_repository_lets_the_commit_tool_commit_there() -> TestResult {
    let fixture = Fixture::new("commit-nested")?;
    let tree = fixture.root();
    let nested = |name: &str| -> TestResult {
        std::fs::create_dir_all(tree.join(name))?;
        let at = tree.join(name);
        fixture.git_at(&at, &["init", "-q", "-b", "main"])?;
        std::fs::write(at.join("f"), "one\n")?;
        fixture.git_at(&at, &["add", "f"])?;
        fixture.git_at(&at, &["commit", "-q", "-m", "first"])?;
        std::fs::write(at.join("f"), "two\n")?;
        Ok(())
    };
    nested("present")?;
    writfold_runtime::git::host::open(None, &[&tree], false)?;
    nested("cloned")?;
    let tool = fixture.tool(tree.clone());
    for name in ["present", "cloned"] {
        let file = tree.join(name).join("f").display().to_string();
        let barred = call(&tool, "Say two", &[&format!("{name}/f")], None);
        let said = plan_of(&barred)?.barred.clone().unwrap_or_default();
        let folder = tree.join(name).display().to_string();
        let step = format!(
            "{name} is a repository of its own, committed apart; next: the operator types /work {folder}, then call commit with these full paths and no others: {folder}/f"
        );
        assert_eq!(said, step);
        work(&tool, &tree, name)?;
        let call = call(&tool, "Say two", &[&file], None);
        assert_eq!(plan_of(&call)?.places, [Place::Inside], "{name}");
        let out = ran(&tool, &call);
        assert_eq!(out.status, Status::Ok, "{name}: {}", out.text);
        let at = tree.join(name);
        assert_eq!(
            fixture.git_at(&at, &["log", "-1", "--format=%s"])?,
            "Say two"
        );
    }
    Ok(())
}

/// A repository at `name` in the tree with one commit and `f` changed since.
fn nested(fixture: &Fixture, name: &str) -> TestResult {
    let at = fixture.root().join(name);
    std::fs::create_dir_all(&at)?;
    fixture.git_at(&at, &["init", "-q", "-b", "main"])?;
    std::fs::write(at.join("f"), "one\n")?;
    fixture.git_at(&at, &["add", "f"])?;
    fixture.git_at(&at, &["commit", "-q", "-m", "first"])?;
    std::fs::write(at.join("f"), "two\n")?;
    Ok(())
}

/// What a commit of `paths` is judged to touch, or why it is not made.
fn judged(tool: &Commit, paths: &[&str]) -> Result<Vec<Place>, String> {
    let call = call(tool, "Say two", paths, None);
    let plan = plan_of(&call).map_err(str::to_owned)?;
    match &plan.barred {
        Some(why) => Err(why.clone()),
        None => Ok(plan.places.clone()),
    }
}

/// With the KB the tree, `/work` on a nested repository reserves what the
/// tree does and no less; a commit names one repository.
#[test]
fn a_nested_work_folder_reserves_what_the_tree_reserves() -> TestResult {
    let fixture = Fixture::new("commit-reserved")?;
    let tree = fixture.root();
    nested(&fixture, "lib")?;
    let tool = fixture.tool(tree.clone());
    let full = |path: &str| tree.join(path).display().to_string();
    for paths in [&["a", "lib/f"][..], &["lib"], &["a", "lib"]] {
        let said = judged(&tool, paths);
        assert!(
            said.is_err_and(|why| why.contains("committed apart")),
            "{paths:?}"
        );
    }
    work(&tool, &tree, "lib")?;
    fixture.write("lib/.writfold/x", "x\n")?;
    fixture.write(".writfold/x", "x\n")?;
    fixture.write("a", "two\n")?;
    for path in [full("lib/.writfold/x"), full("lib/.git/config")] {
        assert_eq!(judged(&tool, &[&path]), Ok(vec![Place::Reserved]), "{path}");
    }
    for path in [full("a"), full(".writfold/x")] {
        let said = judged(&tool, &[&full("lib/f"), &path]);
        assert_eq!(said, Ok(vec![Place::Inside, Place::Outside]), "{path}");
    }
    Ok(())
}

/// A KB apart from the tree stays reserved, also inside a work folder.
#[test]
fn a_kb_apart_from_the_tree_stays_reserved_in_a_work_folder() -> TestResult {
    let fixture = Fixture::new("commit-apart")?;
    let tree = fixture.root();
    nested(&fixture, "lib")?;
    fixture.write("lib/notes/record", "r\n")?;
    let mut tool = fixture.tool(tree.clone());
    work(&tool, &tree, "lib")?;
    let full = |path: &str| tree.join(path).display().to_string();
    tool.kb = tree.join("lib/notes");
    let said = judged(&tool, &[&full("lib/notes/record")]);
    assert_eq!(said, Ok(vec![Place::Reserved]));
    // A folder of such a KB is no work folder at all.
    let at = crate::work::Session {
        tree: &tree,
        kb: &tree.join("lib"),
        home: None,
        roots: &crate::roots::Roots::default(),
    };
    for named in ["lib", "lib/notes"] {
        let writfold_harness::event::WorkAsk::Add { place, .. } = crate::work::typed(named, at)?
        else {
            return Err("not an add".into());
        };
        assert!(!writfold_core::native::approval::workable(place), "{named}");
    }
    Ok(())
}

#[test]
fn work_on_a_submodule_lets_the_commit_tool_commit_there() -> TestResult {
    let fixture = Fixture::new("commit-submodule")?;
    let source = Fixture::new("commit-submodule-source")?;
    let tree = fixture.root();
    let from = source.root().display().to_string();
    let allow = "protocol.file.allow=always";
    fixture.git(&["-c", allow, "submodule", "add", "-q", &from, "sub"])?;
    fixture.git(&["commit", "-q", "-m", "sub"])?;
    writfold_runtime::git::host::open(None, &[&tree], false)?;
    std::fs::write(tree.join("sub/a"), "two\n")?;
    let tool = fixture.tool(tree.clone());
    let said = judged(&tool, &["sub/a"]);
    assert!(
        said.as_ref().is_err_and(|why| why.contains("/work")),
        "{said:?}"
    );
    work(&tool, &tree, "sub")?;
    let file = tree.join("sub/a").display().to_string();
    let call = call(&tool, "Say two", &[&file], None);
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    let at = tree.join("sub");
    assert_eq!(
        fixture.git_at(&at, &["log", "-1", "--format=%s"])?,
        "Say two"
    );
    Ok(())
}

/// A child cannot add a work folder, so its refusal names no command of the
/// operator's screen (#1585).
#[test]
fn a_childs_commit_refusal_says_to_report_what_is_needed() {
    let mut barred = Some(
        "lib is a repository of its own, committed apart; next: the operator types /work /r/lib, then call commit with these full paths and no others: /r/lib/f"
            .to_owned(),
    );
    super::super::plan::for_a_child(&mut barred);
    assert_eq!(
        barred.as_deref(),
        Some(
            "lib is a repository of its own, committed apart; next: say in your report that /r/lib has to be a work folder: only the operator can add one"
        )
    );
}
