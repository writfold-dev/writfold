//! Every registered tool behind the one way into it (#1350).
mod git_flow;
use super::*;
use writfold_harness::id::{AgentId, CallId};
use writfold_harness::port::Tools as _;
use writfold_harness::tool::{Allowed, Call, Status, perform};
use writfold_harness::wants::Unread;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn world() -> Result<(writfold_runtime::testdir::Dir, Where), Box<dyn std::error::Error>> {
    let dir = writfold_runtime::testdir::Dir::new("tooling")?;
    std::fs::create_dir_all(dir.join("inventory/assets"))?;
    let git = std::process::Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["init", "-q"])
        .status()?;
    if !git.success() {
        return Err("git init failed".into());
    }
    let at = std::fs::canonicalize(&dir)?;
    let place = Where {
        kb: at.clone(),
        run: "r".into(),
        cwd: at,
        session: "s1".into(),
        clock: None,
        instructions: false,
        work: Vec::new(),
        no_kept: false,
        mode: None,
        settings: None,
    };
    Ok((dir, place))
}

fn call(tool: &str) -> Call {
    Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: tool.into(),
        kind: writfold_harness::tool::Kind::Shell,
        subject: "touch ran".into(),
        args: "{}".into(),
        net: false,
        shows: Vec::new(),
        commit: None,
    }
}

/// The names of the registered tools; a new field stops this compiling.
fn registered(set: &tools::CoreTools) -> [&'static str; 16] {
    let tools::CoreTools {
        read: _,
        edit: _,
        run: _,
        search: _,
        kb: _,
        skill: _,
        deliver: _,
        publish: _,
        commit: _,
        worktree: _,
        push: _,
        forward: _,
        merge: _,
        web: _,
        adopt: _,
        report: _,
        compose: _,
        task: _,
        trees: _,
    } = set;
    [
        "read", "edit", "run", "search", "kb", "skill", "deliver", "publish", "commit", "worktree",
        "push", "forward", "merge", "web", "adopt", "report",
    ]
}

#[test]
fn no_tool_runs_without_what_it_was_judged_to_hold() -> TestResult {
    let (_dir, at) = world()?;
    let mut policy = CorePolicy::open(&at.kb, &at.cwd, &at.session, None)?;
    policy.run = Some(at.run.clone());
    let set = tool_set(&at, &mut policy);
    for name in registered(&set) {
        let tool = set.find(name).ok_or(name)?;
        let nothing = perform(
            tool,
            &call(name),
            (&Allowed::host(Vec::new()), &Unread),
            &mut |_| {},
        );
        assert_eq!(nothing.status, Status::Error, "{name}");
        assert!(nothing.did.is_empty(), "{name}: {:?}", nothing.did);
        assert!(nothing.text.starts_with("not run:"), "{name}");
    }
    assert!(!at.cwd.join("ran").exists());
    Ok(())
}

#[test]
fn load_kept_activates_valid_folders_names_stale_ones_and_respects_no_kept() -> TestResult {
    let (dir, mut at) = world()?;
    let ref_dir = dir.join("ref-docs");
    let work_dir = dir.join("work-lib");
    let gone_dir = dir.join("missing-dir");
    std::fs::create_dir_all(&ref_dir)?;
    std::fs::create_dir_all(&work_dir)?;
    let ref_real = std::fs::canonicalize(&ref_dir)?;
    let work_real = std::fs::canonicalize(&work_dir)?;
    let op_dir = dir.join("op-config/writfold");
    std::fs::create_dir_all(&op_dir)?;
    std::fs::write(
        op_dir.join("harness.toml"),
        format!(
            "schema = \"writfold-harness/1\"\n[[hold]]\nin = \"{}\"\nscopes = [\"read:{}\", \"work:{}\", \"read:{}\"]\n",
            at.cwd.display(),
            ref_real.display(),
            work_real.display(),
            gone_dir.display(),
        ),
    )?;
    let loaded = std::sync::Arc::new(crate::standings::Settings::load(
        Some(&op_dir),
        None,
        &at.cwd,
        &at.kb,
        Some(dir.path()),
    )?);
    at.settings = Some(loaded);

    let mut policy = CorePolicy::open(&at.kb, &at.cwd, &at.session, None)?;
    policy.run = Some(at.run.clone());
    let set = tool_set(&at, &mut policy);

    let mut driver = Driver::default();
    flagged(&mut driver, &at, &set, false)?;
    let mut engine = Engine::new().0;
    let mut model = writfold_harness::mock::ScriptedModel::default();
    let mut mock_policy = writfold_harness::mock::MockPolicy::default();
    let tools = writfold_harness::mock::MockTools { tools: Vec::new() };
    let mut ports = writfold_harness::drive::Ports {
        model: &mut model,
        policy: &mut mock_policy,
        tools: &tools,
        journal: None,
    };
    let views = driver.settle(&mut engine, &mut ports, 100);
    let notices: Vec<String> = views
        .into_iter()
        .filter_map(|v| match v {
            writfold_harness::event::View::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        notices
            .iter()
            .any(|n| n.contains("2 folders kept from earlier sessions · /work lists them")),
        "{notices:?}"
    );
    assert!(
        notices
            .iter()
            .any(|n| n.contains(&gone_dir.display().to_string()) && n.contains("dropped")),
        "{notices:?}"
    );

    // `--no-kept` loads nothing.
    at.no_kept = true;
    let mut driver_no = Driver::default();
    flagged(&mut driver_no, &at, &set, false)?;
    let mut engine_no = Engine::new().0;
    let views_no = driver_no.settle(&mut engine_no, &mut ports, 100);
    assert!(views_no.is_empty(), "{views_no:?}");
    Ok(())
}
