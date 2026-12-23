//! The project's `AGENTS.md` given at session start (#846): the block the
//! operator sees, a ledger line that meets a rule for a whole read, and
//! nothing at all when it is turned off.
use super::*;

const WHOLE_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"agents-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"src/**\"]\nrequire = [\"saw:file.read.whole:AGENTS.md\"]\naction = \"deny\"\n";
const READS: &str = r#"{"prompt": "Read the config.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"text": "Read it."}, "done"]
 ]}"#;

/// The fixture with `AGENTS.md` committed and the one rule that asks for it.
fn told_world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    for rule in ["guidelines-first", "look-it-up"] {
        std::fs::remove_file(kb.join(format!(".writfold/guards/{rule}.toml")))?;
    }
    put(&kb.join(".writfold/guards/agents-first.toml"), WHOLE_FIRST)?;
    put(
        &kb.join("AGENTS.md"),
        "A plover is a flaky test.\nKeep it short.\n",
    )?;
    git(&kb, &["add", "AGENTS.md"])?;
    git(&kb, &["commit", "-q", "-m", "instructions"])?;
    put(&script_of(&kb), READS)?;
    Ok((dir, kb, run))
}

fn session(kb: &Path, run: &str, more: &[&str]) -> TestResult<String> {
    let home = kb.with_file_name("home");
    std::fs::create_dir_all(&home)?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", "s-told"])
        .args(more)
        .arg("--script")
        .arg(script_of(kb))
        .output()?;
    let out = [out.stdout, out.stderr].concat();
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn the_load_is_shown_and_is_the_whole_read_a_rule_asks_for() -> TestResult {
    let (_dir, kb, run) = told_world("told")?;
    let text = session(&kb, &run, &[])?;
    in_order(
        &text,
        &[
            "◆ Instructions(1 file)",
            "⎿ AGENTS.md@",
            "the project's · 41 B · sha256 ",
            "complete · 1 file · 41 B",
            "● Read(src/config.rs)",
            "status: done",
        ],
    );
    assert!(!text.contains("refused"), "{text}");
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-told.jsonl"))?;
    let first: Value = serde_json::from_str(ledger.lines().next().ok_or("an empty ledger")?)?;
    assert_eq!(first["tool"], "instructions");
    assert_eq!(first["actor_type"], "host");
    assert_eq!(first["path"], "AGENTS.md");
    assert_eq!(first["lines"]["returned"], first["lines"]["total"]);
    let journals = String::from_utf8(
        writfold_runtime::testdir::command("grep")
            .args(["-rl", "--include=*.json*", "plover"])
            .arg(kb.join(".git/writfold"))
            .output()?
            .stdout,
    )?;
    assert_eq!(journals, "", "the text is in no journal or ledger");
    Ok(())
}

#[test]
fn turned_off_nothing_is_loaded_shown_or_credited() -> TestResult {
    let (_dir, kb, run) = told_world("off")?;
    let flag = session(&kb, &run, &["--no-instructions"])?;
    let mine = kb
        .with_file_name("home")
        .join(".config/writfold/harness.toml");
    put(
        &mine,
        "schema = \"writfold-harness/1\"\n[instructions]\nload = false\n",
    )?;
    std::fs::remove_dir_all(kb.join(".git/writfold"))?;
    let setting = session(&kb, &run, &[])?;
    for text in [flag, setting] {
        assert!(!text.contains("Instructions("), "{text}");
        assert!(
            text.contains("refused at pre-tool by rule agents-first"),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_project_file_cannot_turn_it_off() -> TestResult {
    let (_dir, kb, run) = told_world("project-off")?;
    put(
        &kb.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[instructions]\nload = false\n",
    )?;
    let text = session(&kb, &run, &[])?;
    assert!(
        text.contains("line 3: a project file cannot set `[instructions] load`"),
        "{text}"
    );
    Ok(())
}
