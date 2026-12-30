//! A file that is not a regular file, a pipe or a link to one, ends every
//! call that meets it: it is refused by name, or taken as the link it is.
use super::*;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long a session over a handful of files may take before it is taken
/// to be waiting for what never comes.
const LIMIT: Duration = Duration::from_secs(30);

/// What `command` said and how it ended. It leads a process group of its
/// own, which is killed with all it started when it ends or at the limit.
pub(super) fn bounded(mut command: Command, log: &Path) -> TestResult<(String, i32)> {
    let out = std::fs::File::create(log)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .process_group(0)
        .spawn()?;
    let group = rustix::process::Pid::from_child(&child);
    let end = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if Instant::now() >= end {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Gone already when the session started nothing that stayed.
    let _gone = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    child.wait()?;
    let text = String::from_utf8_lossy(&std::fs::read(log)?).into_owned();
    match status {
        Some(status) => Ok((text, status.code().unwrap_or(-1))),
        None => Err(format!("never ended: {text}").into()),
    }
}

pub(super) fn pipe(at: &Path) -> TestResult {
    let made = writfold_runtime::testdir::command("mkfifo")
        .arg(at)
        .status()?;
    assert!(made.success(), "mkfifo");
    Ok(())
}

/// The session of `turns` in `kb`, bounded.
pub(super) fn session(
    kb: &Path,
    run: &str,
    turns: &str,
    home: Option<&Path>,
) -> TestResult<(String, i32)> {
    put(
        &script_of(kb),
        &format!(r#"{{"prompt": "go", "turns": {turns}}}"#),
    )?;
    let mut command = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", "s-irr", "--script"])
        .arg(script_of(kb));
    if let Some(home) = home {
        command.env("HOME", home).env_remove("XDG_CONFIG_HOME");
    }
    bounded(command, &kb.with_file_name("said.log"))
}

/// What the session kept of its calls and their results.
fn journal(kb: &Path) -> TestResult<String> {
    let mut all = String::new();
    for entry in std::fs::read_dir(kb.join(".git/writfold/journal"))? {
        all.push_str(&String::from_utf8_lossy(&std::fs::read(entry?.path())?));
    }
    Ok(all)
}

/// A world with `pipe`, and `link` that leads to it.
fn piped(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    pipe(&kb.join("pipe"))?;
    std::os::unix::fs::symlink("pipe", kb.join("link"))?;
    Ok((dir, kb, run))
}

/// One call, and what its session said.
fn called(name: &str, (tool, kind, subject, args): (&str, &str, &str, &str)) -> TestResult<String> {
    let (_dir, kb, run) = piped(name)?;
    let call = serde_json::json!({"call":
        {"tool": tool, "kind": kind, "subject": subject, "args": args}});
    let (said, code) = session(&kb, &run, &format!(r#"[[{call}], ["done"]]"#), None)?;
    assert_eq!(code, 0, "{said}");
    Ok(said + &journal(&kb)?)
}

#[test]
fn read_refuses_a_pipe_by_name_and_a_link_to_one() -> TestResult {
    for subject in ["pipe", "link"] {
        let said = called(
            &format!("irr-read-{subject}"),
            ("read", "read", subject, ""),
        )?;
        let wanted = format!("{subject} is not a regular file");
        assert!(said.contains(&wanted), "{said}");
    }
    Ok(())
}

#[test]
fn edit_refuses_a_pipe_and_a_link_to_one() -> TestResult {
    for subject in ["pipe", "link"] {
        let args = r#"{"before": "a", "after": "b"}"#;
        let said = called(
            &format!("irr-edit-{subject}"),
            ("edit", "write", subject, args),
        )?;
        assert!(said.contains("is not a file in the work tree"), "{said}");
    }
    Ok(())
}

#[test]
fn search_ends_over_a_pipe_and_a_link_to_one() -> TestResult {
    for (at, subject) in [".", "pipe", "link"].iter().enumerate() {
        let args = serde_json::json!({"pattern": "Keep", "path": subject}).to_string();
        called(
            &format!("irr-search-{at}"),
            ("search", "read", subject, &args),
        )?;
    }
    Ok(())
}

#[test]
fn commit_takes_a_link_as_the_link_it_is() -> TestResult {
    // A link to a pipe, and one to a file of two lines.
    for (at, (subject, to)) in [("link", "pipe"), (".", "pipe"), ("link", "docs/rust.md")]
        .iter()
        .enumerate()
    {
        let (_dir, kb, run) = piped(&format!("irr-commit-{at}"))?;
        std::fs::remove_file(kb.join("link"))?;
        std::os::unix::fs::symlink(to, kb.join("link"))?;
        let args = serde_json::json!({"message": "take the link", "paths": [subject]}).to_string();
        let call = serde_json::json!({"call":
            {"tool": "commit", "kind": "commit", "subject": subject, "args": args}});
        git(&kb, &["config", "user.name", "t"])?;
        git(&kb, &["config", "user.email", "t@example.invalid"])?;
        // The operator's own file lets a commit be made: a script has no one
        // to ask.
        let home = kb.with_file_name("home");
        put(
            &home.join(".config/writfold/harness.toml"),
            "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"commit\"]\n",
        )?;
        let turns = format!(r#"[[{call}], ["done"]]"#);
        let (said, code) = session(&kb, &run, &turns, Some(&home))?;
        assert_eq!(code, 0, "{said}");
        let held = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&kb)
            .args(["ls-tree", "HEAD", "link"])
            .output()?;
        let held = String::from_utf8_lossy(&held.stdout);
        assert!(held.starts_with("120000 "), "{held}\n{said}");
        // What was shown for it: one line, the path it holds.
        assert!(journal(&kb)?.contains("+1 -0"), "{said}");
    }
    Ok(())
}

#[test]
fn a_session_says_which_of_its_files_is_no_file() -> TestResult {
    for (at, name) in ["harness.toml", "agents/x.toml", "agents/x.md"]
        .iter()
        .enumerate()
    {
        let (_dir, kb, run) = world(&format!("irr-start-{at}"))?;
        let file = kb.join(".writfold").join(name);
        std::fs::create_dir_all(file.parent().ok_or("no folder")?)?;
        pipe(&file)?;
        let (said, code) = session(&kb, &run, r#"[["done"]]"#, None)?;
        assert_ne!(code, 0, "{name}: {said}");
        assert!(said.contains(name), "{name}: {said}");
        assert!(said.contains("not a regular file"), "{name}: {said}");
    }
    Ok(())
}

#[test]
fn a_harness_file_that_is_a_link_to_a_file_is_read() -> TestResult {
    let (_dir, kb, run) = world("irr-linked")?;
    put(
        &kb.join("narrowed.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"network\"]\n",
    )?;
    std::os::unix::fs::symlink("../narrowed.toml", kb.join(".writfold/harness.toml"))?;
    let (said, code) = session(&kb, &run, r#"[["done"]]"#, None)?;
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("cannot have `[hold]`"), "{said}");
    Ok(())
}

#[test]
fn the_kb_tool_has_no_standard_input_to_read() -> TestResult {
    for (at, line) in ["plan set --from -", "gate cover g --from - --by me"]
        .iter()
        .enumerate()
    {
        let said = called(&format!("irr-stdin-{at}"), ("kb", "kb", line, ""))?;
        assert!(said.contains("the kb tool has none"), "{line}: {said}");
    }
    Ok(())
}
