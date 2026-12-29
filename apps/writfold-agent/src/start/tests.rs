use super::*;
use std::path::Path;
use std::process::Command;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn scratch(name: &str) -> std::io::Result<Dir> {
    Dir::new(&format!("start-{name}"))
}

fn git_init(dir: &Path) -> TestResult {
    std::fs::create_dir_all(dir)?;
    let done = Command::new("git").args(["init", "-q"]).arg(dir).status()?;
    done.success().then_some(()).ok_or("git init failed".into())
}

fn make_kb(dir: &Path) -> TestResult {
    git_init(dir)?;
    std::fs::create_dir_all(dir.join("inventory/assets"))?;
    Ok(())
}

fn core(args: &[&str], at: &Path) -> writfold_app::kb::Outcome {
    writfold_app::kb::main(
        &args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>(),
        at.to_path_buf(),
    )
}

#[test]
fn an_explicit_kb_wins_over_the_setting_and_home() -> TestResult {
    let top = scratch("flag")?;
    let (home, project) = (top.join("home"), top.join("proj"));
    git_init(&project)?;
    make_kb(&top.join("mine"))?;
    std::fs::create_dir_all(project.join(".writfold"))?;
    std::fs::write(project.join(SETTING), "kb = \"nowhere\"\n")?;
    let got = chosen(Some(top.join("mine")), None, &project, &home)?;
    assert_eq!((got.root, got.via), (top.join("mine"), Via::Flag));
    assert!(!home.join("kb").exists());
    Ok(())
}

#[test]
fn the_project_setting_wins_over_home_from_a_subdirectory() -> TestResult {
    let top = scratch("setting")?;
    let (home, project) = (top.join("home"), top.join("proj"));
    make_kb(&home.join("kb"))?;
    git_init(&project)?;
    make_kb(&top.join("elsewhere"))?;
    std::fs::create_dir_all(project.join(".writfold"))?;
    std::fs::create_dir_all(project.join("src/deep"))?;
    std::fs::write(project.join(SETTING), "# the KB\nkb = \"../elsewhere\"\n")?;
    let got = chosen(None, None, &project.join("src/deep"), &home)?;
    assert_eq!(got.via, Via::Project);
    assert!(got.root.ends_with("elsewhere") && !got.made);
    Ok(())
}

#[test]
fn a_setting_may_use_the_home_folder() -> TestResult {
    let top = scratch("tilde")?;
    let (home, project) = (top.join("home"), top.join("proj"));
    make_kb(&home.join("notes"))?;
    git_init(&project)?;
    std::fs::create_dir_all(project.join(".writfold"))?;
    std::fs::write(project.join(SETTING), "kb = \"~/notes\"\n")?;
    assert_eq!(
        chosen(None, None, &project, &home)?.root,
        home.join("notes")
    );
    Ok(())
}

#[test]
fn a_missing_configured_path_is_refused_and_never_created() -> TestResult {
    let top = scratch("missing")?;
    let (home, project) = (top.join("home"), top.join("proj"));
    git_init(&project)?;
    std::fs::create_dir_all(project.join(".writfold"))?;
    std::fs::write(project.join(SETTING), "kb = \"gone\"\n")?;
    let why = chosen(None, None, &project, &home)
        .err()
        .ok_or("accepted")?;
    assert!(why.contains("gone") && why.contains("kb init"), "{why}");
    assert!(!project.join("gone").exists() && !home.join("kb").exists());
    Ok(())
}

#[test]
fn home_kb_is_created_once_as_a_real_kb() -> TestResult {
    let top = scratch("home")?;
    let (home, cwd) = (top.join("home"), top.join("nowhere"));
    std::fs::create_dir_all(&home)?;
    std::fs::create_dir_all(&cwd)?;
    let first = chosen(None, None, &cwd, &home)?;
    assert_eq!((first.via, first.made), (Via::Home, true));
    assert!(home.join("kb/inventory/assets").is_dir() && home.join("kb/.git").exists());
    let second = chosen(None, None, &cwd, &home)?;
    assert!(!second.made);
    Ok(())
}

#[test]
fn a_home_kb_folder_that_is_not_a_kb_is_refused() -> TestResult {
    let top = scratch("notkb")?;
    std::fs::create_dir_all(top.join("home/kb"))?;
    let why = chosen(None, None, &top, &top.join("home"))
        .err()
        .ok_or("accepted")?;
    assert!(why.contains("not a Writfold KB"), "{why}");
    Ok(())
}

fn fresh_kb(name: &str) -> Result<(Dir, PathBuf), Box<dyn std::error::Error>> {
    let top = scratch(name)?;
    let root = top.join("kb");
    git_init(&root)?;
    let init = core(&["init", "."], &root);
    if init.code != 0 {
        return Err(format!("kb init failed: {}", init.stderr).into());
    }
    Ok((top, root))
}

#[test]
fn a_run_is_started_when_none_is_open_then_reused_as_current() -> TestResult {
    let (top, root) = fresh_kb("newrun")?;
    let project = top.join("myproj");
    git_init(&project)?;
    let first = run(None, &root, &project)?;
    assert_eq!(first.how, How::New);
    assert!(first.id.starts_with("run-"), "{}", first.id);
    let again = run(None, &root, &project)?;
    assert_eq!(
        (again.id.as_str(), again.how),
        (first.id.as_str(), How::Current)
    );
    let shown = core(&["runs", "--open"], &root).stdout;
    assert!(
        shown.contains("myproj") || shown.contains("Harness session"),
        "{shown}"
    );
    Ok(())
}

#[test]
fn several_open_runs_and_none_current_are_listed_not_guessed() -> TestResult {
    let (top, root) = fresh_kb("several")?;
    let mut ids = Vec::new();
    for task in ["one", "two"] {
        let out = core(
            &[
                "checkpoint",
                "--new-run",
                "--project",
                "p",
                "--task",
                task,
                "--note",
                "n",
            ],
            &root,
        );
        ids.push(
            out.stdout
                .split_whitespace()
                .find(|w| w.starts_with("run-"))
                .map(str::to_owned),
        );
    }
    // Another work tree has no current pointer of its own, and the shared
    // one is the clone's: take it away so none is current.
    let state = root.join(".git/writfold");
    if state.exists() {
        std::fs::remove_dir_all(&state)?;
    }
    let cwd = top.join("elsewhere");
    std::fs::create_dir_all(&cwd)?;
    let why = run(None, &root, &cwd).err().ok_or("picked one")?;
    assert!(
        why.contains("--run") && why.contains("one") && why.contains("two"),
        "{why}"
    );
    let chosen = run(Some("run-x".into()), &root, &cwd)?;
    assert_eq!((chosen.id.as_str(), chosen.how), ("run-x", How::Flag));
    Ok(())
}

#[test]
fn the_start_line_names_the_kb_and_the_run() {
    let kb = Kb {
        root: "/h/kb".into(),
        via: Via::Home,
        made: true,
    };
    let run = Run {
        id: "run-1".into(),
        how: How::New,
        passed: None,
    };
    assert_eq!(
        line(&kb, &run),
        "KB /h/kb (~/kb, just created), run run-1 (new)"
    );
}

#[test]
fn the_branch_is_read_as_it_stands() -> TestResult {
    let dir = scratch("branch")?;
    assert_eq!(branch(&dir), None, "no repository");
    git_init(&dir)?;
    let git = |args: &[&str]| -> TestResult {
        let done = Command::new("git")
            .arg("-C")
            .arg(&*dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .status()?;
        done.success().then_some(()).ok_or("git failed".into())
    };
    git(&["checkout", "-q", "-b", "fix/timeout"])?;
    assert_eq!(
        branch(&dir).as_deref(),
        Some("fix/timeout"),
        "no commit yet"
    );
    git(&["commit", "-q", "--allow-empty", "-m", "one"])?;
    git(&["checkout", "-q", "--detach"])?;
    let short = branch(&dir).unwrap_or_default();
    let short = short.strip_prefix("detached at ").unwrap_or_default();
    assert!(short.len() >= 4 && short.chars().all(|c| c.is_ascii_hexdigit()));
    Ok(())
}

#[test]
fn a_tree_that_is_or_holds_home_is_refused_and_one_under_it_is_not() -> TestResult {
    let dir = scratch("tree-home")?;
    let home = dir.join("people/u");
    let project = home.join("src/demo");
    std::fs::create_dir_all(&project)?;
    let link = dir.join("link");
    std::os::unix::fs::symlink(&home, &link)?;
    for refused in [
        home.as_path(),
        &dir.join("people"),
        &dir,
        &link,
        Path::new("/"),
    ] {
        let why = tree(refused, &home).err().unwrap_or_default();
        assert!(
            why.contains("home folder"),
            "{}: {why:?}",
            refused.display()
        );
        assert!(why.contains("next: start it inside a project"), "{why}");
        // The home folder named through a link is the same folder.
        assert!(tree(refused, &link).is_err(), "{}", refused.display());
    }
    // A name that only starts alike is another folder.
    std::fs::create_dir_all(dir.join("people/user"))?;
    for taken in [&project, &home.join("src"), &dir.join("people/user")] {
        assert_eq!(tree(taken, &home), Ok(()), "{}", taken.display());
    }
    Ok(())
}

/// In a repository no asset of its project names, the only open run is not
/// taken for being the only one: a new run starts and the line says why.
#[test]
fn a_run_of_another_project_is_neither_current_nor_the_only_one() -> TestResult {
    let (top, root) = fresh_kb("otherproject")?;
    let made = core(
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "alpha",
            "--task",
            "one",
            "--note",
            "n",
        ],
        &root,
    );
    let other = (made.stdout.split_whitespace())
        .find(|word| word.starts_with("run-"))
        .ok_or("no run")?
        .to_owned();
    let project = top.join("elsewhere");
    git_init(&project)?;
    // The shared pointer alone, as a run made in the KB leaves it: the
    // shell that runs the tests may name a session of its own.
    let state = root.join(".git/writfold");
    std::fs::remove_dir_all(&state)?;
    writfold_kb::runs::set_current(&state, &other)?;
    let chosen = run(None, &root, &project)?;
    assert_eq!(chosen.how, How::New);
    assert_ne!(chosen.id, other);
    let said = chosen.passed.ok_or("nothing said")?;
    assert!(
        said.contains(&format!("run {other} (alpha) was not taken")),
        "{said}"
    );
    // With no pointer at all it is still not the only open run of this place.
    std::fs::remove_dir_all(&state)?;
    let other_tree = top.join("third");
    git_init(&other_tree)?;
    let close = core(&["status", &chosen.id, "--set", "closed"], &root);
    assert_eq!(close.code, 0, "{}", close.stderr);
    let chosen = run(None, &root, &other_tree)?;
    assert_eq!(chosen.how, How::New);
    assert!(chosen.passed.is_some());
    Ok(())
}

/// A session that takes no run of another project opens its own, and a gate
/// it runs files the receipt there, not in the run the shared pointer named.
#[test]
fn a_gate_of_that_session_files_in_its_own_run() -> TestResult {
    let (top, root) = fresh_kb("ownrun")?;
    std::fs::create_dir_all(root.join(".writfold/gates"))?;
    std::fs::write(
        root.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"code\"]\n",
    )?;
    let made = core(
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "alpha",
            "--task",
            "one",
            "--note",
            "n",
        ],
        &root,
    );
    let other = (made.stdout.split_whitespace())
        .find(|word| word.starts_with("run-"))
        .ok_or("no run")?
        .to_owned();
    let project = top.join("elsewhere");
    git_init(&project)?;
    std::fs::write(project.join("code"), "x\n")?;
    for args in [&["add", "code"][..], &["commit", "-qm", "one"]] {
        let done = Command::new("git")
            .current_dir(&project)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .status()?;
        assert!(done.success(), "{args:?}");
    }
    let state = root.join(".git/writfold");
    std::fs::remove_dir_all(&state)?;
    writfold_kb::runs::set_current(&state, &other)?;
    let chosen = run(None, &root, &project)?;
    assert_ne!(chosen.id, other);
    let args = ["gate", "run", "unit", "--kb"]
        .map(str::to_owned)
        .into_iter()
        .chain([root.display().to_string()])
        .collect::<Vec<_>>();
    let gate = writfold_app::kb::main(&args, project.clone());
    assert_eq!(gate.code, 0, "{}{}", gate.stdout, gate.stderr);
    let receipts = |id: &str| {
        let dir = writfold_kb::runs::dir_of(&root, id);
        std::fs::read_dir(root.join(dir).join("gates")).map_or(0, |all| all.count())
    };
    assert!(receipts(&chosen.id) > 0, "{}", gate.stdout);
    assert_eq!(receipts(&other), 0);
    Ok(())
}

#[test]
fn the_variable_and_a_kb_above_are_followed_as_the_command_line_does() -> TestResult {
    let top = scratch("order")?;
    let (home, above) = (top.join("home"), top.join("above"));
    let var = top.join("var");
    for kb in [&above, &var, &home.join("kb")] {
        make_kb(kb)?;
    }
    std::fs::create_dir_all(above.join("plain"))?;
    let got = chosen(None, Some(&var), &above.join("plain"), &home)?;
    assert_eq!((got.root, got.via), (var, Via::Variable));
    let got = chosen(None, None, &above.join("plain"), &home)?;
    assert_eq!((got.root, got.via), (above, Via::Above));
    let why = chosen(None, Some(&top.join("gone")), &top, &home).err();
    assert!(why.ok_or("accepted")?.contains("WRITFOLD_KB"));
    Ok(())
}
