//! End-to-end checks for #1314 (kept folders via `[[hold]]` with `in = "..."`),
//! `--no-kept`, absent sitting ignoring kept folders, and `--accept-tool-roots`
//! offering both work-tree and KB project files (#1677).
use std::path::Path;
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let out = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(())
}

#[test]
fn kept_folders_are_ignored_in_absent_sitting_and_no_kept_flag_is_accepted() -> TestResult {
    let dir = Dir::new("kept-absent")?;
    let kb = dir.join("kb");
    let ref_dir = dir.join("ref");
    let home = dir.join("home");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join("a.txt"), "hello\n")?;
    put(&ref_dir.join("note.txt"), "outside note\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-qm", "init"])?;
    let kb_real = std::fs::canonicalize(&kb)?;
    let ref_real = std::fs::canonicalize(&ref_dir)?;

    put(
        &home.join(".config/writfold/harness.toml"),
        &format!(
            "schema = \"writfold-harness/1\"\n[[hold]]\nin = \"{}\"\nscopes = [\"read:{}\"]\n",
            kb_real.display(),
            ref_real.display(),
        ),
    )?;
    let script = dir.join("script.json");
    put(
        &script,
        &format!(
            "{{\"prompt\": \"Read outside.\", \"turns\": [[{{\"call\": {{\"tool\": \"read\", \"kind\": \"read\", \"subject\": \"{}/note.txt\", \"args\": \"\"}}}}], [\"done\"]]}}",
            ref_real.display()
        ),
    )?;

    // Absent sitting (`--script`): kept folders are NOT loaded, so reading outside is refused.
    let out = command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", dir.join("tmp"))
        .current_dir(&kb_real)
        .args(["--kb"])
        .arg(&kb_real)
        .args(["--session", "s-absent", "--script"])
        .arg(&script)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("there is no operator"),
        "absent sitting must not activate kept folders: {text}"
    );
    assert!(!text.contains("kept from earlier sessions"), "{text}");

    // `--no-kept` is accepted cleanly by the CLI.
    let out2 = command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", dir.join("tmp"))
        .current_dir(&kb_real)
        .args(["--kb"])
        .arg(&kb_real)
        .args(["--no-kept", "--session", "s-no-kept", "--script"])
        .arg(&script)
        .output()?;
    assert!(
        out2.status.code() != Some(2),
        "--no-kept was refused: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    Ok(())
}

#[test]
fn accept_tool_roots_offers_both_work_tree_and_kb_project_files() -> TestResult {
    let dir = Dir::new("accept-both")?;
    let tree = dir.join("work");
    let kb = dir.join("kb");
    let home = dir.join("home");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::create_dir_all(tree.join(".writfold"))?;
    std::fs::create_dir_all(kb.join(".writfold"))?;
    std::fs::create_dir_all(home.join(".tools-a"))?;
    std::fs::create_dir_all(home.join(".tools-b"))?;
    git(&tree, &["init", "-q"])?;
    git(&kb, &["init", "-q"])?;
    put(
        &tree.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"~/.tools-a\"]\n",
    )?;
    put(
        &kb.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"~/.tools-b\"]\n",
    )?;
    // Piped "y\ny\n" accepts both files in one run.
    let mut child = command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .current_dir(&tree)
        .args(["--kb"])
        .arg(&kb)
        .arg("--accept-tool-roots")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        stdin.write_all(b"y\ny\n")?;
    }
    let out = child.wait_with_output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(".tools-a"),
        "missing work-tree tool root: {text}"
    );
    assert!(text.contains(".tools-b"), "missing KB tool root: {text}");
    Ok(())
}
