//! Every registered tool behind the one way into it (#1350).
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
        mode: None,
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
fn registered(set: &tools::CoreTools) -> [&'static str; 13] {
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
        web: _,
        adopt: _,
        report: _,
        task: _,
        trees: _,
    } = set;
    [
        "read", "edit", "run", "search", "kb", "skill", "deliver", "publish", "commit", "worktree",
        "web", "adopt", "report",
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
