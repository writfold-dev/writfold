//! Shared fixtures and ledger/receipt helpers for followed-flow integration tests.
use serde_json::json;
use std::path::Path;
use std::process::Command;
use writfold_kb::guard::{
    event::{Kind, SiteEvent},
    ledger, skill_decl,
};
use writfold_kb::hook::{self, HookEnv, HookOutput};
use writfold_kb::workspace::Workspace;

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub fn git(dir: &Path, args: &[&str]) -> TestResult {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

pub fn make_fixture(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, Workspace)> {
    let dir = writfold_runtime::testdir::Dir::new(name)?;
    let root = dir.path();
    for rel in [
        "inventory/assets",
        ".writfold/flows",
        ".writfold/skills",
        ".writfold/gates",
        "services/api",
        "services/db",
        "services/misc",
        "checks",
    ] {
        std::fs::create_dir_all(root.join(rel))?;
    }
    write_fixture_files(root)?;
    git(root, &["init", "-q"])?;
    git(root, &["add", "."])?;
    git(root, &["commit", "-q", "-m", "init"])?;
    let ws = writfold_kb::workspace::discover(Some(root), root)?;
    Ok((dir, ws))
}

fn write_fixture_files(root: &Path) -> TestResult {
    std::fs::write(
        root.join("services/api/handler.rs"),
        "pub fn handle() -> i32 {\n    1\n}\n",
    )?;
    std::fs::write(
        root.join("services/db/query.rs"),
        "pub fn query() -> i32 {\n    2\n}\n",
    )?;
    std::fs::write(
        root.join("services/misc/other.rs"),
        "pub fn other() -> i32 {\n    3\n}\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/change.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"change\"\n\
         title = \"A change to a service\"\n\
         words = [\"fix\", \"change\"]\n\
         steps = [\"research\", \"change\", \"deliver\"]\n\
         [[before]]\n\
         id = \"special-edit\"\n\
         kinds = [\"write\"]\n\
         paths = [\"services/special/**\"]\n\
         require = [\"saw:skill:api-style\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/skills/api-style.toml"),
        "schema = \"writfold-skill/1\"\n\
         id = \"api-style\"\n\
         applies_to = [\"services/api/**\"]\n\
         instructions = \"always validate inputs v1\"\n",
    )?;
    std::fs::write(
        root.join(".writfold/skills/db-style.toml"),
        "schema = \"writfold-skill/1\"\n\
         id = \"db-style\"\n\
         applies_to = [\"services/db/**\"]\n\
         instructions = \"use prepared statements v1\"\n",
    )?;
    std::fs::write(root.join("checks/unit.sh"), "#!/bin/sh\nexit 0\n")?;
    std::fs::write(
        root.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\n\
         id = \"unit\"\n\
         version = 1\n\
         class = \"mechanical\"\n\
         argv = [\"sh\", \"checks/unit.sh\"]\n\
         workdir = \".\"\n\
         timeout_seconds = 60\n\
         scope = [\"services/**\"]\n",
    )?;
    Ok(())
}

pub fn write_hook(root: &Path, sid: &str, rel: &str) -> HookOutput {
    let input = json!({
        "hook_event_name": "PreToolUse",
        "session_id": sid,
        "cwd": root.display().to_string(),
        "tool_name": "Write",
        "tool_input": {"file_path": rel},
    });
    let env = HookEnv {
        kb: Some(root.to_path_buf()),
        cwd: root.to_path_buf(),
        now: Some(200),
        home: None,
    };
    hook::run("pre-tool-use", &input.to_string(), &env)
}

pub fn append_skill_load(
    ledger_path: &Path,
    root: &Path,
    sid: &str,
    skill: &str,
    at: i64,
) -> TestResult {
    let digest = match skill_decl::declared(root, root, skill) {
        skill_decl::Decl::Declared { digest, .. } => digest,
        other => return Err(format!("unexpected decl: {other:?}").into()),
    };
    let mut load = SiteEvent::new(Kind::Skill, "test");
    load.tool = "Skill".into();
    load.session = Some(sid.into());
    load.subject = Some(skill.into());
    ledger::append(
        ledger_path,
        &ledger::line_with(&load, (at, "test", root), Some(digest)),
    )?;
    Ok(())
}

pub fn append_search(
    ledger_path: &Path,
    root: &Path,
    sid: &str,
    at: i64,
    hits: &[String],
    cut: bool,
) -> TestResult {
    let mut ev = SiteEvent::new(Kind::Tool, "test");
    ev.tool = "search".into();
    ev.session = Some(sid.into());
    ev.subject = Some("handle".into());
    ledger::append(
        ledger_path,
        &ledger::line_with_search(&ev, (at, "test", root), None, hits, cut),
    )?;
    Ok(())
}

pub fn append_read(ledger_path: &Path, root: &Path, sid: &str, rel: &str, at: i64) -> TestResult {
    let mut ev = SiteEvent::new(Kind::FileRead, "test");
    ev.tool = "read".into();
    ev.session = Some(sid.into());
    ev.subject = Some(rel.into());
    ledger::append(ledger_path, &ledger::line(&ev, at, "test", root))?;
    Ok(())
}

pub fn make_receipt(
    root: &Path,
    seq: u64,
    exit: i32,
) -> TestResult<writfold_kb::gate::receipt::Receipt> {
    let def = writfold_kb::gate::def::find_repository(root, Some(root), "unit")?;
    let scoped = writfold_kb::gate::subject::Scoped {
        digest: "sha256:0000".into(),
        paths: 1,
        dirty: 0,
        dirty_digest: None,
    };
    let eval = writfold_kb::gate::exec::Evaluation {
        ending: writfold_core::gate::Ending::Exited(exit),
        exit_code: Some(exit),
        signal: None,
        timed_out: false,
        error: None,
        duration_ms: 10,
        stdout: writfold_runtime::process::Tail::default(),
        stderr: writfold_runtime::process::Tail::default(),
        contained: None,
    };
    let raw = writfold_kb::gate::receipt::bytes(&writfold_kb::gate::receipt::Facts {
        definition: &def,
        run: "run-1",
        repo: "repo",
        repository_key: None,
        commit: "0000000",
        scoped: &scoped,
        evaluation: &eval,
        subject_moved: false,
        recorded: "2026-12-30T00:00:00Z",
        seq,
        kept: None,
        record: None,
        premises: &[],
        base: None,
        declarations: None,
        saw: &[],
    });
    let text = String::from_utf8(raw)?;
    writfold_kb::gate::receipt::parse(&text, "run-1", "unit-20261230-000000.json")
        .map_err(|e| format!("receipt parse: {e}").into())
}
