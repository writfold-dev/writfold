//! Integration & scripted acceptance tests for #858 (`push`) and #1313
//! (`worktree` beside a shown repository, `forward`, and contained Git
//! `next:` lines).
mod fake;

use fake::{calls, done, serve};
use std::path::Path;
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn make_hook(path: &Path, marker: &Path) -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    put(
        path,
        &format!("#!/bin/sh\necho ran >> '{}'\n", marker.display()),
    )?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let done = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !done.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&done.stderr)
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
}

fn init_repo(at: &Path, file: &str, body: &str) -> TestResult {
    put(&at.join(file), body)?;
    git(at, &["init", "-q", "-b", "main"])?;
    git(at, &["add", file])?;
    git(at, &["commit", "-q", "-m", "fixture"])?;
    Ok(())
}

fn run_agent(
    dir: &Path,
    kb: &Path,
    extra_args: &[&str],
    asked: &[(&str, serde_json::Value)],
) -> TestResult<String> {
    let mut streams: Vec<String> = asked
        .iter()
        .map(|(name, arguments)| calls(name, &arguments.to_string()))
        .collect();
    streams.push(done());
    let (base, seen) = serve(streams)?;
    let mut cmd = command(env!("CARGO_BIN_EXE_writfold-agent"));
    cmd.env("TMPDIR", dir.join("tmp"))
        .env("HOME", dir.join("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("OPENAI_BASE_URL", base)
        .env("OPENAI_API_KEY", "test-key")
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--session", "s-pf", "--model", "openai"])
        .args(extra_args)
        .args(["--prompt", "Go."]);
    let out = cmd.output()?;
    let sent = seen.lock().map(|all| all.join("\n")).unwrap_or_default();
    Ok(String::from_utf8_lossy(&out.stdout).into_owned()
        + &String::from_utf8_lossy(&out.stderr)
        + &sent)
}

#[test]
fn push_lands_on_bare_remote_without_running_pre_push_hook() -> TestResult {
    let dir = Dir::new("push-bare")?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    let bare = dir.join("remote.git");
    std::fs::create_dir_all(&bare)?;
    git(&bare, &["init", "--bare", "-q"])?;
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    git(
        &kb,
        &["remote", "add", "origin", &bare.display().to_string()],
    )?;
    let marker = dir.join("pre-push-ran");
    make_hook(&kb.join(".git/hooks/pre-push"), &marker)?;
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"publish\"]\n",
    )?;
    let local_tip = git(&kb, &["rev-parse", "refs/heads/main"])?;
    let text = run_agent(
        &dir,
        &kb,
        &[],
        &[("push", serde_json::json!({"branch": "main"}))],
    )?;
    assert!(!marker.exists(), "pre-push hook must not run: {text}");
    assert!(text.contains("hooks not run: pre-push"), "{text}");
    assert!(text.contains("coverage=complete"), "{text}");
    let remote_tip = git(&bare, &["rev-parse", "refs/heads/main"])?;
    assert_eq!(remote_tip, local_tip, "{text}");
    Ok(())
}

#[test]
fn non_fast_forward_push_is_refused_verbatim_and_never_forced() -> TestResult {
    let dir = Dir::new("push-nonff")?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    let other = dir.join("other");
    let bare = dir.join("remote.git");
    std::fs::create_dir_all(&bare)?;
    git(&bare, &["init", "--bare", "-q"])?;
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    git(
        &kb,
        &["remote", "add", "origin", &bare.display().to_string()],
    )?;
    git(&kb, &["push", "-q", "origin", "main"])?;
    // Advance remote via a second clone so `kb` diverges.
    git(
        &dir,
        &[
            "clone",
            "-q",
            "-b",
            "main",
            &bare.display().to_string(),
            "other",
        ],
    )?;
    put(&other.join("a"), "remote-change\n")?;
    git(&other, &["add", "a"])?;
    git(&other, &["commit", "-q", "-m", "remote-advance"])?;
    git(&other, &["push", "-q", "origin", "main"])?;
    let remote_before = git(&bare, &["rev-parse", "refs/heads/main"])?;
    // Diverge locally in `kb`.
    put(&kb.join("a"), "local-change\n")?;
    git(&kb, &["commit", "-qam", "local-diverge"])?;
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"publish\"]\n",
    )?;
    let text = run_agent(
        &dir,
        &kb,
        &[],
        &[(
            "push",
            serde_json::json!({"branch": "main", "remote": "origin"}),
        )],
    )?;
    assert!(text.contains("nothing pushed"), "{text}");
    assert!(
        text.contains("non-fast-forward") || text.contains("rejected"),
        "{text}"
    );
    let remote_after = git(&bare, &["rev-parse", "refs/heads/main"])?;
    assert_eq!(remote_after, remote_before, "remote must not be rewritten");
    Ok(())
}

#[test]
fn forward_refuses_missing_non_ff_and_dirty_and_skips_hooks() -> TestResult {
    let dir = Dir::new("fwd-cases")?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    // Create a topic branch with an extra commit ahead of main.
    git(&kb, &["checkout", "-q", "-b", "ahead"])?;
    put(&kb.join("b"), "new\n")?;
    git(&kb, &["add", "b"])?;
    git(&kb, &["commit", "-q", "-m", "add b"])?;
    // Create a diverged branch.
    git(&kb, &["checkout", "-q", "main"])?;
    git(&kb, &["checkout", "-q", "-b", "diverged"])?;
    put(&kb.join("c"), "div\n")?;
    git(&kb, &["add", "c"])?;
    git(&kb, &["commit", "-q", "-m", "diverge"])?;
    // Switch back to main.
    git(&kb, &["checkout", "-q", "main"])?;
    // Plant both post-merge and post-checkout hooks.
    let marker = dir.join("fwd-hook-ran");
    make_hook(&kb.join(".git/hooks/post-merge"), &marker)?;
    make_hook(&kb.join(".git/hooks/post-checkout"), &marker)?;
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"commit\"]\n",
    )?;
    // 1. Missing commit refusal.
    let missing = run_agent(
        &dir,
        &kb,
        &[],
        &[("forward", serde_json::json!({"to": "nonexistent-ref"}))],
    )?;
    assert!(
        missing.contains("not a commit that is here locally"),
        "{missing}"
    );
    // 2. Non-fast-forward refusal: from `diverged`, `ahead` is not a descendant.
    git(&kb, &["checkout", "-q", "diverged"])?;
    let non_ff = run_agent(
        &dir,
        &kb,
        &[],
        &[("forward", serde_json::json!({"to": "ahead"}))],
    )?;
    assert!(non_ff.contains("not a fast-forward"), "{non_ff}");
    // 3. Changed file standing in the way: back on main, untracked `b` collides with `ahead`.
    git(&kb, &["checkout", "-q", "main"])?;
    put(&kb.join("b"), "untracked-blocker\n")?;
    let blocked = run_agent(
        &dir,
        &kb,
        &[],
        &[("forward", serde_json::json!({"to": "ahead"}))],
    )?;
    assert!(
        blocked.contains("changed files stand in the way"),
        "{blocked}"
    );
    std::fs::remove_file(kb.join("b"))?;
    // 4. Clean fast-forward succeeds, skips post-merge & post-checkout, and names both!
    let _ = std::fs::remove_file(&marker);
    let ok_out = run_agent(
        &dir,
        &kb,
        &[],
        &[("forward", serde_json::json!({"to": "ahead"}))],
    )?;
    assert!(!marker.exists(), "hooks must not run: {ok_out}");
    assert!(ok_out.contains("post-merge"), "{ok_out}");
    assert!(ok_out.contains("post-checkout"), "{ok_out}");
    assert!(ok_out.contains("hooks not run:"), "{ok_out}");
    assert_eq!(
        git(&kb, &["rev-parse", "HEAD"])?,
        git(&kb, &["rev-parse", "ahead"])?
    );
    Ok(())
}

#[test]
fn contained_git_stash_ends_with_next_line_naming_outside() -> TestResult {
    if !writfold_runtime::contain::available() {
        eprintln!("containment unavailable; skipping contained git stash test");
        return Ok(());
    }
    let dir = Dir::new("stash-next")?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join("a"), "changed\n")?;
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    let text = run_agent(
        &dir,
        &kb,
        &[],
        &[(
            "run",
            serde_json::json!({"command": "set -eu; git stash", "write": true}),
        )],
    )?;
    assert!(text.contains("no tool of Writfold"), "{text}");
    assert!(text.contains("outside"), "{text}");
    Ok(())
}

#[test]
fn contained_run_refuses_git_push_and_fast_forward_commands_before_any_box() -> TestResult {
    let dir = Dir::new("run-refuse-git")?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    for (cmd, expected) in [
        ("git push origin main", "use the push tool"),
        ("git merge --ff-only main", "use the forward tool"),
        ("git pull --ff-only origin main", "use the forward tool"),
        ("git rebase main", "use the forward tool"),
    ] {
        let text = run_agent(
            &dir,
            &kb,
            &[],
            &[("run", serde_json::json!({"command": cmd}))],
        )?;
        assert!(text.contains(expected), "{cmd}: {text}");
    }
    Ok(())
}
