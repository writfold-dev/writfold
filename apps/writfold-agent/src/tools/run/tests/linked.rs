//! Git in a linked worktree (#845): its state is under another checkout,
//! which the sandbox hides; a contained command reads it and never writes it.
use super::*;

fn git(cwd: &std::path::Path, args: &[&str]) -> TestResult {
    let done = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    done.status.success().then_some(()).ok_or(said)
}

#[test]
fn git_reads_in_a_linked_worktree_and_nothing_there_can_be_written() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let main = Dir::new("run-linked-main").map_err(|e| e.to_string())?;
    let place = Dir::new("run-linked-side").map_err(|e| e.to_string())?;
    let main_at = std::fs::canonicalize(&main).map_err(|e| e.to_string())?;
    let side = std::fs::canonicalize(&place)
        .map_err(|e| e.to_string())?
        .join("side");
    std::fs::write(main_at.join("only-in-main"), "x").map_err(|e| e.to_string())?;
    git(&main_at, &["init", "-q"])?;
    git(&main_at, &["commit", "-q", "--allow-empty", "-m", "one"])?;
    git(
        &main_at,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "topic",
            &side.display().to_string(),
        ],
    )?;
    let mut run = tool("linked")?;
    run.tree = side.clone();
    run.kb = side;
    let common = main_at.join(".git");
    let line = format!(
        "git status --short && git diff && git log -1 --format=%s && git rev-parse --abbrev-ref HEAD; \
         echo x > {c}/hooks/planted; echo x > {c}/worktrees/side/planted; ls {m}",
        c = common.display(),
        m = main_at.display()
    );
    let out = run.run_given(
        &call(&line, serde_json::json!({"write": true})),
        &mut |_| {},
    );
    assert!(out.text.contains("one\ntopic\n"), "{}", out.text);
    assert!(!common.join("hooks/planted").exists(), "{}", out.text);
    assert!(!common.join("worktrees/side/planted").exists());
    assert!(!out.text.contains("only-in-main"), "{}", out.text);
    Ok(())
}
