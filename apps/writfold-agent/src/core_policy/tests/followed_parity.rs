//! Hook vs native harness (`CorePolicy`) parity for followed flows (#1883),
//! `applies_to` guidelines (#1885), and sealed checks (#1889).
use super::*;
use writfold_harness::tool::{Call, Outcome, Receipt, Status};
use writfold_kb::gate::seal::{self, SealSpec};
use writfold_kb::guard::{event::Kind as EventKind, ledger, skill_decl};

fn followed_kb(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let at = writfold_runtime::testdir::Dir::new(&format!("policy-followed-{name}"))?;
    let root = at.path().to_path_buf();
    std::fs::create_dir_all(root.join("inventory/assets"))?;
    std::fs::create_dir_all(root.join(".writfold/flows"))?;
    std::fs::create_dir_all(root.join(".writfold/skills"))?;
    std::fs::create_dir_all(root.join(".writfold/gates"))?;
    std::fs::create_dir_all(root.join("services/api"))?;
    std::fs::create_dir_all(root.join("checks"))?;
    std::fs::write(
        root.join("services/api/handler.rs"),
        "pub fn handle() -> i32 {\n    1\n}\n",
    )?;
    std::fs::write(root.join("checks/unit.sh"), "#!/bin/sh\nexit 0\n")?;
    std::fs::write(
        root.join(".writfold/flows/change.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"change\"\n\
         words = [\"fix\"]\n\
         steps = [\"research\", \"change\", \"deliver\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/skills/api-style.toml"),
        "schema = \"writfold-skill/1\"\n\
         id = \"api-style\"\n\
         applies_to = [\"services/api/**\"]\n\
         instructions = \"validate inputs v1\"\n",
    )?;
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
    let ok = Process::new("git")
        .arg("-C")
        .arg(&root)
        .args(["init", "-q"])
        .status()?;
    if !ok.success() {
        return Err("git init failed".into());
    }
    Ok((at, root))
}

fn compare_write(policy: &mut CorePolicy, env: &HookEnv, root: &Path, rel: &str) -> (bool, bool) {
    let hook_out = writfold_kb::hook::run(
        "pre-tool-use",
        &serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s-parity",
            "cwd": root.display().to_string(),
            "tool_name": "Write",
            "tool_input": {"file_path": rel},
        })
        .to_string(),
        env,
    );
    let call = Call {
        net: false,
        shows: Vec::new(),
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "edit".into(),
        kind: Kind::Write,
        subject: rel.into(),
        args: "{}".into(),
        commit: None,
    };
    let harness_verdict = policy.consult(Asked {
        site: Site::PreTool,
        agent: AgentId::MAIN,
        call: Some(&call),
        outcome: None,
        said: None,
    });
    (
        hook_out.stdout.is_empty(),
        harness_verdict.decision == Ruling::Pass,
    )
}

fn load_skill_into_ledger(
    ws: &writfold_kb::workspace::Workspace,
    root: &Path,
    sid: &str,
    skill: &str,
) -> TestResult<PathBuf> {
    let digest = match skill_decl::declared(root, root, skill) {
        skill_decl::Decl::Declared { digest, .. } => digest,
        other => return Err(format!("unexpected decl: {other:?}").into()),
    };
    let ledger_path = ledger::path(ws, sid).ok_or("ledger path")?;
    let mut load = writfold_kb::guard::event::SiteEvent::new(EventKind::Skill, "test");
    load.tool = "skill".into();
    load.session = Some(sid.into());
    load.subject = Some(skill.into());
    ledger::append(
        &ledger_path,
        &ledger::line_with(&load, (1_700_000_001, "test", root), Some(digest)),
    )?;
    Ok(ledger_path)
}

fn verify_search_ledger(policy: &mut CorePolicy, ledger_path: &Path) -> TestResult {
    let search_call = Call {
        net: false,
        shows: Vec::new(),
        id: CallId(2),
        agent: AgentId::MAIN,
        tool: "search".into(),
        kind: Kind::Read,
        subject: "handle".into(),
        args: r#"{"path":"."}"#.into(),
        commit: None,
    };
    let search_out = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "services/api/handler.rs#L1: pub fn handle() -> i32 {\n# 1 of 1 matches shown\n"
            .into(),
        receipt: Receipt {
            record: None,
            source: Some(".@worktree".into()),
            coverage: Coverage::Partial { left: 1 },
            lines: None,
        },
    };
    let post = policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&search_call),
        outcome: Some(&search_out),
        said: None,
    });
    assert_eq!(post.decision, Ruling::Pass);
    let read_back = ledger::read(ledger_path);
    let search_line = read_back
        .lines
        .iter()
        .find(|l| l.tool == "search")
        .ok_or("missing search ledger line")?;
    assert!(
        search_line
            .search_hits
            .iter()
            .any(|h| h == "services/api/handler.rs"),
        "{:?}",
        search_line.search_hits
    );
    assert!(search_line.search_cut);
    Ok(())
}

#[test]
fn hooks_and_native_harness_decide_identically_from_same_fixture() -> TestResult {
    let (_at, root) = followed_kb("parity")?;
    let ws = writfold_kb::workspace::discover(Some(&root), &root)?;
    seal::seal_run(
        &ws,
        "run-p",
        &root,
        &[SealSpec {
            gate: "unit".into(),
            held_out: false,
            extra_paths: vec!["checks/unit.sh".into()],
            caught: 3,
            planted: 4,
        }],
    )?;

    let mut policy = CorePolicy::open(&root, &root, "s-parity", Some(1_700_000_000))?;
    let env = HookEnv {
        kb: Some(root.clone()),
        cwd: root.clone(),
        now: Some(1_700_000_000),
        home: None,
    };

    let hook_prompt = writfold_kb::hook::run(
        "user-prompt-submit",
        &serde_json::json!({
            "hook_event_name": "UserPromptSubmit",
            "session_id": "s-hook",
            "cwd": root.display().to_string(),
            "prompt": "/change update handler",
        })
        .to_string(),
        &env,
    );
    let harness_prompt = policy.consult(Asked {
        site: Site::PromptSubmit,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some("/change update handler"),
    });
    assert!(hook_prompt.stdout.contains("flow: change (named)"));
    assert!(
        harness_prompt
            .injected
            .iter()
            .any(|i| i.text.contains("flow: change (named)")),
        "{:?}",
        harness_prompt.injected
    );

    assert_eq!(
        compare_write(&mut policy, &env, &root, "services/api/handler.rs"),
        (false, false)
    );
    assert_eq!(
        compare_write(&mut policy, &env, &root, "checks/unit.sh"),
        (false, false)
    );

    let ledger_path = load_skill_into_ledger(&ws, &root, "s-parity", "api-style")?;
    assert_eq!(
        compare_write(&mut policy, &env, &root, "services/api/handler.rs"),
        (true, true)
    );

    verify_search_ledger(&mut policy, &ledger_path)?;
    Ok(())
}
