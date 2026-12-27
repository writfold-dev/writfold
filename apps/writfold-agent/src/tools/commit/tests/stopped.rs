//! A Git that is stopped, or whose session is killed, leaves no lock
//! behind (#1546).
use super::*;
use std::time::{Duration, Instant};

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
        .args([&format!("tools::commit::tests::stopped::{name}"), "--exact"])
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
