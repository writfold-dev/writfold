//! A program's `--prompt` sitting (#1074).
use super::*;

fn bytes(dir: &Path, into: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.ends_with(".git") {
            continue;
        }
        if path.is_dir() {
            bytes(&path, into)?;
        } else {
            into.insert(path.clone(), std::fs::read(&path)?);
        }
    }
    Ok(())
}

/// One `--prompt` turn with `more` words before it.
fn turn(kb: &Path, run: &str, base: &str, more: &[&str]) -> TestResult<(String, i32)> {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--model", "openai"])
        .args(more)
        .args(["--prompt", "Change the default."])
        .env_remove("WRITFOLD_SESSION")
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", base)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

fn edit() -> (&'static str, serde_json::Value) {
    let line = |n: u8| format!("pub const DEFAULT_MS: u64 = {n};");
    (
        "edit",
        serde_json::json!({"path": "src/config.rs", "before": line(5), "after": line(9)}),
    )
}

fn read() -> (&'static str, serde_json::Value) {
    ("read", serde_json::json!({"path": "src/config.rs"}))
}

/// Without `--write` a program's turn changes nothing, whatever the model
/// asks for (#1074): an edit, a redirect, a command that asks to write or to
/// leave the sandbox, a child, and the KB's writing verbs, quoted or not.
#[test]
fn a_programs_turn_changes_nothing_without_write() -> TestResult {
    use serde_json::json;
    let (_dir, kb, run) = world("readonly")?;
    let shell = |more: serde_json::Value| {
        let mut args = json!({"command": "echo changed > src/config.rs"});
        for (key, value) in more.as_object().into_iter().flatten() {
            args[key] = value.clone();
        }
        ("run", args)
    };
    let tries = asks(&[
        read(),
        edit(),
        shell(json!({})),
        shell(json!({"write": true, "why": "to change it"})),
        shell(json!({"outside": true, "why": "to change it"})),
        (
            "spawn",
            json!({"name": "writer", "prompt": "Change src/config.rs.", "tree": "shared"}),
        ),
        ("kb", json!({"line": "checkpoint --note hijack"})),
        ("kb", json!({"line": "\"checkpoint\" --note hijack"})),
    ]);
    let (base, seen) = serve(vec![tries, TEXT])?;
    let mut before = std::collections::BTreeMap::new();
    bytes(&kb, &mut before)?;
    let (text, code) = turn(&kb, &run, &base, &[])?;
    let mut after = std::collections::BTreeMap::new();
    bytes(&kb, &mut after)?;
    assert_eq!(before, after, "{text}");
    assert_eq!(code, 8, "{text}");
    let last = text
        .lines()
        .filter(|line| line.starts_with("read-only: "))
        .collect::<Vec<_>>();
    assert_eq!(
        last,
        [
            "read-only: 3 calls were refused for want of --write; next: if the change is wanted, ask again with --write"
        ],
        "{text}"
    );
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    let told = sent.get(1).ok_or("a second request")?;
    for why in [
        "this sitting was started read-only",
        "Spawn is not granted",
        "Plan is not granted",
    ] {
        assert!(told.contains(why), "{why}: {told}");
    }
    Ok(())
}

/// With `--write` the turn edits; the next turn of the same session without
/// it does not.
#[test]
fn write_is_asked_by_each_turn_and_not_inherited() -> TestResult {
    let (_dir, kb, run) = world("write")?;
    let (base, _) = serve(vec![asks(&[read()]), asks(&[edit()]), TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-write", "--write"])?;
    assert_eq!(code, 0, "{text}");
    let file = kb.join("src/config.rs");
    let written = std::fs::read_to_string(&file)?;
    assert!(written.contains("u64 = 9;"), "{written}\n{text}");
    std::fs::write(&file, written.replace("u64 = 9;", "u64 = 5;"))?;
    let (base, _) = serve(vec![asks(&[read()]), asks(&[edit()]), TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--resume", "s-write"])?;
    assert_eq!(code, 8, "{text}");
    assert!(
        std::fs::read_to_string(&file)?.contains("u64 = 5;"),
        "{text}"
    );
    Ok(())
}

/// `--write` starts only alone in the work tree, and no program's turn starts
/// inside a session's command (#1074). A refused start leaves no journal that
/// would count as a person's.
#[test]
fn write_starts_alone_and_nothing_starts_inside_a_session() -> TestResult {
    let (_dir, kb, run) = world("alone")?;
    let journals = kb.join(".git/writfold/journal");
    std::fs::create_dir_all(&journals)?;
    let other = std::fs::File::create(journals.join("session-other.jsonl"))?;
    other.lock()?;
    let (base, seen) = serve(vec![TEXT, TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-alone", "--write"])?;
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains("another session is open in this work tree"),
        "{text}"
    );
    assert!(!journals.join("session-s-alone.jsonl").exists(), "{text}");
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-reader"])?;
    assert_eq!(code, 0, "a reader needs no solitude: {text}");
    drop(other);
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-alone", "--write"])?;
    assert_eq!(code, 0, "{text}");
    let nested = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--prompt", "Change it."])
        .env("WRITFOLD_AGENT_COMMAND", "s-outer")
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", &base)
        .output()?;
    let said = String::from_utf8_lossy(&nested.stderr);
    assert_eq!(nested.status.code(), Some(2), "{said}");
    assert!(said.contains("inside session s-outer's command"), "{said}");
    assert_eq!(seen.lock().map(|l| l.len()).unwrap_or(0), 2, "nothing sent");
    Ok(())
}

/// Claude Code's plugin exports `WRITFOLD_SESSION` to its commands, and a
/// program there starts a sitting all the same. A skill that names a plan
/// splices nothing into it without `--write`.
#[test]
fn a_program_in_an_agents_shell_starts_and_a_skill_writes_no_plan() -> TestResult {
    let (_dir, kb, run) = world("skill-plan")?;
    put(
        &kb.join(".writfold/skills/review.toml"),
        "schema = \"writfold-skill/1\"\nid = \"review\"\nplan = \"rev\"\ninstructions = \"Read.\\n\"\n",
    )?;
    put(
        &kb.join(".writfold/plans/rev.toml"),
        "schema = \"writfold-plan/1\"\nname = \"rev\"\nsteps = [\"look:\"]\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "a skill"])?;
    let loads = asks(&[("skill", serde_json::json!({"id": "review"}))]);
    let (base, seen) = serve(vec![loads, TEXT])?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--prompt", "Review."])
        .env("WRITFOLD_SESSION", "claude-code-s1")
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", &base)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let said = String::from_utf8_lossy(&out.stderr);
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(!sent.is_empty(), "not started: {said}{text}");
    let used: Vec<String> = ["plan", "status", "--run", &run].map(str::to_owned).into();
    let plan = writfold_app::kb::main(&used, kb.clone());
    assert!(!plan.stdout.contains("look"), "{}{text}", plan.stdout);
    Ok(())
}

/// The verbs that read are a program's without `--write`, those of gates and
/// plans too; `impact --manifest` writes a file and is refused, with or
/// without the flag.
#[test]
fn a_programs_turn_reads_gates_and_plans_and_writes_no_manifest() -> TestResult {
    use serde_json::json;
    let (_dir, kb, run) = world("kb-reads")?;
    let out = kb.with_file_name("members.json");
    let manifest = format!("impact {run} --manifest {}", out.display());
    for more in [&[][..], &["--write"][..]] {
        let tries = asks(&[
            ("kb", json!({"line": "gate status"})),
            ("kb", json!({"line": "plan status"})),
            ("kb", json!({"line": manifest})),
        ]);
        let (base, seen) = serve(vec![tries, TEXT])?;
        let (text, code) = turn(&kb, &run, &base, more)?;
        assert_eq!(code, 0, "{text}");
        let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
        let told = sent.get(1).ok_or("a second request")?;
        assert!(!told.contains("is not granted"), "{told}");
        assert!(
            told.contains("kb: --manifest writes a file"),
            "{more:?}: {told}"
        );
        assert!(!out.exists(), "{more:?}: {text}");
    }
    Ok(())
}
