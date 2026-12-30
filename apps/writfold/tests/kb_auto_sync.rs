//! End-to-end detached child auto-sync tests using the real `writfold` CLI (#1779):
//! one write pushes after the quiet window with no other command, a burst of
//! writes coalesces into one push, and child start counts are verified.
mod own_home;

use own_home::command;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_writfold");

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TestResult<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("writfold-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(cwd: &Path, args: &[&str]) -> TestResult<String> {
    let out = command("git")
        .current_dir(cwd)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn kb_cmd(cwd: &Path, xdg: &Path, log: &Path, args: &[&str]) -> TestResult<(i32, String, String)> {
    let out = command(BIN)
        .current_dir(cwd)
        .args(args)
        .env("XDG_CONFIG_HOME", xdg)
        .env("WRITFOLD_SYNC_BIN", BIN)
        .env("WRITFOLD_SYNC_WINDOW_MS", "150")
        .env("WRITFOLD_SYNC_SPAWN_LOG", log)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

fn setup(name: &str) -> TestResult<(TempDir, PathBuf, PathBuf, PathBuf, PathBuf)> {
    let dir = TempDir::new(name)?;
    let base = dir.0.clone();
    let xdg = base.join("xdg");
    let log = base.join("spawns.log");
    std::fs::create_dir_all(xdg.join("writfold"))?;
    let origin = base.join("origin.git");
    let seed = base.join("seed");
    git(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"])?;
    git(
        &base,
        &["clone", "-q", &origin.display().to_string(), "seed"],
    )?;
    let (code, out, err) = kb_cmd(&seed, &xdg, &log, &["kb", "init"])?;
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(
        seed.join(".writfold/kb.toml"),
        "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"after-write\"\n",
    )?;
    git(&seed, &["add", "-A"])?;
    git(&seed, &["commit", "-q", "-m", "after-write"])?;
    git(&seed, &["push", "-q", "-u", "origin", "main"])?;
    let clone = base.join("clone");
    git(
        &base,
        &["clone", "-q", &origin.display().to_string(), "clone"],
    )?;
    git(&clone, &["config", "user.name", "test"])?;
    git(&clone, &["config", "user.email", "test@example.invalid"])?;
    std::fs::write(
        xdg.join("writfold/config.toml"),
        format!("[push]\nallow = [\"{} main\"]\n", origin.display()),
    )?;
    Ok((dir, origin, clone, xdg, log))
}

fn wait_until_origin_matches(origin: &Path, clone: &Path, timeout: Duration) -> TestResult<bool> {
    let want = git(clone, &["rev-parse", "HEAD"])?;
    let start = Instant::now();
    while start.elapsed() < timeout {
        if git(origin, &["rev-parse", "main"])? == want {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(false)
}

#[test]
fn detached_child_pushes_after_window_and_coalesces_burst() -> TestResult {
    let (_dir, origin, clone, xdg, log) = setup("cli-auto-sync")?;
    let (code, out, err) = kb_cmd(
        &clone,
        &xdg,
        &log,
        &[
            "kb",
            "record",
            "ticket",
            "CLI-1",
            "--title",
            "First auto push",
        ],
    )?;
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        wait_until_origin_matches(&origin, &clone, Duration::from_secs(30))?,
        "detached child did not push first write"
    );
    let spawns_after_first = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .count();
    assert_eq!(spawns_after_first, 1, "expected 1 child start for 1 write");
    for n in 2..=6 {
        let id = format!("CLI-{n}");
        let (code, out, err) = kb_cmd(
            &clone,
            &xdg,
            &log,
            &["kb", "record", "ticket", &id, "--title", "Burst ticket"],
        )?;
        assert_eq!(code, 0, "{out}{err}");
    }
    if !wait_until_origin_matches(&origin, &clone, Duration::from_secs(10))? {
        let sync_json = std::fs::read_to_string(clone.join(".git/writfold/sync.json"))
            .unwrap_or_else(|e| format!("<missing: {e}>"));
        let spawns = std::fs::read_to_string(&log).unwrap_or_default();
        let origin_tip = git(&origin, &["rev-parse", "main"]).unwrap_or_default();
        let clone_tip = git(&clone, &["rev-parse", "HEAD"]).unwrap_or_default();
        return Err(format!(
            "detached child did not push burst\norigin={origin_tip}\nclone={clone_tip}\nspawns={spawns:?}\nsync.json={sync_json}"
        )
        .into());
    }
    let total_spawns = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .count();
    assert!(
        total_spawns <= 3,
        "burst should coalesce into minimal child starts, got {total_spawns}"
    );
    Ok(())
}
