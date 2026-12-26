//! A scripted session over Core's real policy (#483): a read refused with
//! its fix, the fix, the read again, a stop blocked by Core's stop rule,
//! the lookup it owes, and a settled end; the session ledger holds one
//! line per released result, written by the harness. A skill a call owes,
//! loaded by the host (#466); a policy that cannot be read starts no turn;
//! a stop still owed after the limit ends unsettled, with its draft (#467).
use serde_json::Value;
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const READ_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"guidelines-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"src/**\"]\nrequire = [\"saw:file.read:docs/rust.md\"]\naction = \"deny\"\ndescription = \"read the Rust guidelines before the code\"\n";
const LOOKUP_AT_STOP: &str = "schema = \"writfold-guard-rule/1\"\nid = \"look-it-up\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 2\ndescription = \"ask the KB before ending\"\n";
const SCRIPT: &str = r#"{"prompt": "Check the config default against the guidelines.",
 "turns": [
  [{"text": "Reading the config."}, {"call": {"tool": "read", "kind": "read", "subject": "src/config.rs", "args": "L1-L2"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs", "args": "L1-L2"}}],
  ["done"],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
  [{"text": "The default matches the guidelines."}, "done"]
 ]}"#;

/// The script beside a world's KB, one per world.
fn script_of(kb: &Path) -> PathBuf {
    let name = kb
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    kb.with_file_name(format!("{name}.script.json"))
}

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let status = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .status()?;
    if !status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(())
}

/// A KB that is also the work tree: two rules, two files, one run.
fn world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let dir = Dir::new(&format!("agent-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(
        &kb.join("src/config.rs"),
        "pub const DEFAULT_MS: u64 = 5;\npub const MAX_MS: u64 = 50;\npub const RETRIES: u8 = 3;\n",
    )?;
    put(&kb.join("docs/rust.md"), "# Rust\nKeep defaults small.\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture"])?;
    let kb = std::fs::canonicalize(&kb)?;
    let args: Vec<String> = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "review",
        "--note",
        "start",
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();
    let out = writfold_app::kb::main(&args, kb.clone());
    let run = out
        .stdout
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-"))
        .ok_or(format!("no run: {}{}", out.stdout, out.stderr))?
        .to_owned();
    put(
        &kb.join(".writfold/guards/guidelines-first.toml"),
        READ_FIRST,
    )?;
    put(&kb.join(".writfold/guards/look-it-up.toml"), LOOKUP_AT_STOP)?;
    put(&script_of(&kb), SCRIPT)?;
    Ok((dir, kb, run))
}

fn agent(kb: &Path, run: &str, session: &str) -> TestResult<(String, i32)> {
    let script = script_of(kb);
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--script"])
        .arg(script)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

fn in_order(text: &str, wanted: &[&str]) {
    let mut rest = text;
    for line in wanted {
        let found = rest.find(line);
        assert!(found.is_some(), "missing, or out of order: {line}\n{text}");
        rest = rest.get(found.unwrap_or(0) + line.len()..).unwrap_or("");
    }
}

#[test]
fn a_refusal_its_fix_a_blocked_stop_and_a_settled_end_from_core() -> TestResult {
    let (_dir, kb, run) = world("turn")?;
    let (text, code) = agent(&kb, &run, "s-turn")?;
    in_order(
        &text,
        &[
            "● Reading the config.",
            "✗ refused at pre-tool by rule guidelines-first",
            "next: read docs/rust.md",
            "● Read(docs/rust.md)",
            "complete · L1-L2",
            "#1",
            "● Read(src/config.rs)",
            "partial · L1-L2 · 1 line left",
            "#2",
            "✗ refused at stop by rule look-it-up",
            "  next: writfold kb find\n",
            "● Kb(find config)",
            "#3",
            "The default matches the guidelines.",
            "status: done",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-turn.jsonl"))?;
    let lines: Vec<Value> = ledger
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let seen: Vec<(&str, &str)> = lines
        .iter()
        .map(|l| {
            (
                l["kind"].as_str().unwrap_or(""),
                l["via"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("file.read", "harness:writfold-agent"),
            ("file.read", "harness:writfold-agent"),
            ("shell", "harness:writfold-agent"),
        ]
    );
    assert_eq!(lines[1]["lines"]["returned"], 2);
    assert_eq!(lines[2]["subject"], "writfold kb find config");
    Ok(())
}

const NOTES: &str =
    "schema = \"writfold-skill/1\"\nid = \"notes\"\ninstructions = \"Keep notes.\\n\"\n";
const NOTES_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"notes-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"src/**\"]\nrequire = [\"saw:skill:notes\"]\naction = \"deny\"\n";
const SKILL_SCRIPT: &str = r#"{"prompt": "Read the config.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"text": "Read it."}, "done"]
 ]}"#;

/// The fixture with one rule that owes a skill, and no stop rule.
fn owing_world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    put(&kb.join(".writfold/guards/notes-first.toml"), NOTES_FIRST)?;
    put(&kb.join(".writfold/skills/notes.toml"), NOTES)?;
    put(&script_of(&kb), SKILL_SCRIPT)?;
    Ok((dir, kb, run))
}

#[test]
fn an_owed_skill_is_loaded_by_the_host_in_one_model_step() -> TestResult {
    let (_dir, kb, run) = owing_world("skill")?;
    let (text, code) = agent(&kb, &run, "s-skill")?;
    in_order(
        &text,
        &[
            "✗ refused at pre-tool",
            "this call owes the skill notes: the harness loaded it",
            "● Read(src/config.rs)",
            "#2",
            "Read it.",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-skill.jsonl"))?;
    let kinds: Vec<String> = ledger
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|line| line["kind"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(kinds, ["skill", "file.read"]);
    Ok(())
}

const STUBBORN: &str = r#"{"prompt": "Finish.",
 "turns": [["done"], ["done"], [{"text": "Still done."}, "done"]]}"#;

#[test]
fn a_stop_still_owed_after_the_limit_ends_unsettled_and_says_so() -> TestResult {
    let (_dir, kb, run) = world("unsettled")?;
    put(&script_of(&kb), STUBBORN)?;
    let (text, code) = agent(&kb, &run, "s-owed")?;
    let refusals = text.matches("✗ refused at stop").count();
    assert_eq!(refusals, 3, "{text}");
    assert!(
        text.contains("status: ended with work owed; next: writfold kb find"),
        "{text}"
    );
    assert_eq!(code, 3, "{text}");
    let draft = std::fs::read_to_string(kb.join(".git/writfold/drafts/s-owed.json"))?;
    let draft: Value = serde_json::from_str(&draft)?;
    assert_eq!(draft["ended"], "unsettled");
    assert_eq!(draft["last_message"], "Still done.");
    Ok(())
}

/// The journal of `session` in a world (#470).
fn journal_of(kb: &Path, session: &str) -> PathBuf {
    kb.join(".git/writfold/journal")
        .join(format!("session-{session}.jsonl"))
}

fn intents(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|line| line["intent"]["call"].as_u64())
        .collect()
}

#[test]
fn a_crash_after_an_intent_resumes_with_the_call_uncertain_and_never_rerun() -> TestResult {
    let (_dir, kb, run) = world("journal")?;
    let (_, code) = agent(&kb, &run, "s-j")?;
    assert_eq!(code, 0);
    let at = journal_of(&kb, "s-j");
    let whole = std::fs::read_to_string(&at)?;
    let first = *intents(&whole).first().ok_or("no intent journaled")?;
    // The crash: the journal ends right after the first intent.
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    let (said, _) = agent(&kb, &run, "s-j")?;
    // The config read was refused first, so the first call that ran is the guidelines read.
    in_order(
        &said,
        &[
            "resumed ",
            &format!("stopped: call {first} read docs/rust.md could not write"),
        ],
    );
    let after = std::fs::read_to_string(&at)?;
    let ran: Vec<u64> = intents(&after)
        .into_iter()
        .filter(|call| *call == first)
        .collect();
    assert_eq!(ran, [first], "an uncertain call ran again\n{said}");
    assert!(
        after.contains("\"interrupt\""),
        "the open turn was not closed\n{said}"
    );
    // A damaged line in the middle: the history is unknown and nothing starts.
    std::fs::write(&at, format!("{{broken\n{after}"))?;
    let (said, code) = agent(&kb, &run, "s-j")?;
    assert_ne!(code, 0);
    assert!(said.contains("its history is unknown"), "{said}");
    Ok(())
}

#[test]
fn a_session_whose_journal_is_gone_is_missing_history_not_an_empty_run() -> TestResult {
    let (_dir, kb, run) = world("journal-gone")?;
    let (_, code) = agent(&kb, &run, "s-gone")?;
    assert_eq!(code, 0);
    let at = journal_of(&kb, "s-gone");
    std::fs::remove_file(&at)?;
    // The session ledger still holds what the session did: the journal's
    // absence is lost history, and nothing starts over it.
    let (said, code) = agent(&kb, &run, "s-gone")?;
    assert_ne!(code, 0, "{said}");
    assert!(
        said.contains("is missing, but the session ledger"),
        "{said}"
    );
    assert!(said.contains("its local history is lost"), "{said}");
    assert!(!at.exists(), "a journal was created over lost history");
    // A session id nothing has used is a new session, not an error.
    let (said, code) = agent(&kb, &run, "s-new")?;
    assert_eq!(code, 0, "{said}");
    Ok(())
}

const EDIT_SCRIPT: &str = r#"{"prompt": "Set the default to 6.",
 "turns": [
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
  ["done"]
 ]}"#;

#[test]
fn an_edit_is_refused_until_the_file_is_read_then_applied_and_recorded() -> TestResult {
    let (_dir, kb, run) = world("edit")?;
    put(&script_of(&kb), EDIT_SCRIPT)?;
    let (said, code) = agent(&kb, &run, "s-e")?;
    in_order(
        &said,
        &[
            // Refused by the kernel: the session had not read the file.
            "Edit(src/config.rs)",
            "nothing written",
            "Read(src/config.rs)",
            "Edit(src/config.rs)",
            "edited · L1",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(
        config.starts_with("pub const DEFAULT_MS: u64 = 6;\n"),
        "{config}"
    );
    assert!(config.contains("MAX_MS: u64 = 50;"));
    Ok(())
}

const RUN_SCRIPT: &str = r#"{"prompt": "Count the config lines.",
 "turns": [
  [{"call": {"tool": "run", "kind": "shell", "subject": "wc -l < src/config.rs"}}],
  [{"call": {"tool": "run", "kind": "shell", "subject": "echo 7 > src/config.rs"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
  ["done"]
 ]}"#;

#[test]
fn a_command_runs_contained_and_cannot_write_without_a_grant() -> TestResult {
    let (_dir, kb, run) = world("run")?;
    put(&script_of(&kb), RUN_SCRIPT)?;
    let before = std::fs::read_to_string(kb.join("src/config.rs"))?;
    let (said, code) = agent(&kb, &run, "s-r")?;
    assert_eq!(code, 0, "{said}");
    in_order(
        &said,
        &["Run(wc -l < src/config.rs)", "Run(echo 7 > src/config.rs)"],
    );
    // The second command asked for no write: the tree was read-only to it.
    assert_eq!(std::fs::read_to_string(kb.join("src/config.rs"))?, before);
    Ok(())
}

#[path = "scripted/gutter.rs"]
mod gutter;
#[path = "scripted/held_end.rs"]
mod held_end;
#[path = "scripted/instructions.rs"]
mod instructions;
#[path = "scripted/irregular.rs"]
mod irregular;
#[path = "scripted/modes.rs"]
mod modes;
#[path = "scripted/profiles.rs"]
mod profiles;
#[path = "scripted/report.rs"]
mod report;
#[path = "scripted/signals.rs"]
mod signals;
#[path = "scripted/skills.rs"]
mod skills;

#[path = "scripted/attempts.rs"]
mod attempts;
#[path = "scripted/start.rs"]
mod start;
#[path = "scripted/trees.rs"]
mod trees;

/// A session says which keys of the repository's own configuration name
/// programs, never their values, and says nothing for an ordinary
/// repository or one with Git LFS as it installs itself (#1440).
#[test]
fn a_session_starts_by_naming_the_keys_that_name_programs() -> TestResult {
    let (_dir, kb, run) = world("programs")?;
    for (key, value) in [
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.lfs.smudge", "git-lfs smudge -- %f"),
        ("filter.lfs.process", "git-lfs filter-process"),
        ("filter.lfs.required", "true"),
    ] {
        git(&kb, &["config", key, value])?;
    }
    let (text, code) = agent(&kb, &run, "s-ordinary")?;
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("names programs"), "{text}");
    git(&kb, &["config", "filter.x.smudge", "SECRET-VALUE"])?;
    let (text, _) = agent(&kb, &run, "s-named")?;
    let said = "a repository's Git configuration names programs, under: \"filter.x.smudge\"";
    assert!(text.contains(said), "{text}");
    assert!(!text.contains("SECRET-VALUE"), "{text}");
    // A work folder the session starts with is looked at too.
    let other = kb.with_file_name("other");
    std::fs::create_dir_all(&other)?;
    git(&other, &["init", "-q"])?;
    git(&other, &["config", "filter.y.clean", "OTHER-VALUE"])?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-work", "--work"])
        .arg(std::fs::canonicalize(&other)?)
        .arg("--script")
        .arg(script_of(&kb))
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\"filter.y.clean\""), "{text}");
    assert!(!text.contains("OTHER-VALUE"), "{text}");
    Ok(())
}
