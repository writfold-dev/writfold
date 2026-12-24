//! Running a call as the driver does, with the rights it gives.
use super::*;
use writfold_harness::tool::Open;

/// What a session's main agent holds in these tests; the network is not
/// among it, so a test asks for it with the operator's yes.
const SESSION_GRANTS: Grants = Grants {
    read: true,
    write: true,
    shell: true,
    network: false,
    kb: true,
    gate: true,
    plan: true,
    skill: true,
    spawn: true,
    mail: true,
    deliver: true,
    publish: true,
    commit: false,
    ask: true,
};

/// Run a call as the driver does: its rights first. A call the test
/// approved is one the operator said yes to.
pub(super) trait Given {
    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome;
}

impl Given for Run {
    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let answered = (self.approvals.lock()).is_ok_and(|yes| yes.contains(&call.id.0));
        let rights = Rights {
            open: Open::No,
            held: SESSION_GRANTS,
            answered,
        };
        self.rights(call, rights);
        self.run(call, progress)
    }
}

/// A standing that clears folders does not give an agent without write a
/// folder to write (#1202): only the operator's yes to the call does.
#[test]
fn a_standing_gives_no_folder_to_write_to_an_agent_without_write() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("folder-write")?;
    let beyond = Dir::new("run-beyond").map_err(|e| e.to_string())?;
    let beyond_at = std::fs::canonicalize(&beyond).map_err(|e| e.to_string())?;
    let line = format!("echo x > {}/out", beyond_at.display());
    let asked = call(
        &line,
        serde_json::json!({"write": [beyond_at.display().to_string()], "why": "a test"}),
    );
    let rights = Rights {
        open: Open::No,
        held: Grants {
            write: false,
            ..SESSION_GRANTS
        },
        answered: false,
    };
    // Cleared, as a standing clears it.
    run.approve(&asked);
    run.rights(&asked, rights);
    let done = run.run(&asked, &mut |_| {});
    assert!(!beyond_at.join("out").exists(), "{}", done.text);
    Ok(())
}

/// A work folder is the tree's equal for what an agent may write too: an
/// agent without write writes nothing there, by any way of asking (#1293).
#[test]
fn an_agent_without_write_writes_nothing_in_a_work_folder() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("work-child")?;
    let beyond = Dir::new("run-work-child").map_err(|e| e.to_string())?;
    let folder = std::fs::canonicalize(&beyond).map_err(|e| e.to_string())?;
    let at = folder.display().to_string();
    run.work.set(std::slice::from_ref(&at));
    let line = format!("echo x > {at}/out");
    let rights = Rights {
        open: Open::No,
        held: Grants {
            write: false,
            ..SESSION_GRANTS
        },
        answered: false,
    };
    for args in [
        serde_json::json!({}),
        serde_json::json!({"write": true, "why": "a test"}),
        serde_json::json!({"write": [at], "why": "a test"}),
    ] {
        let asked = call(&line, args.clone());
        run.approve(&asked);
        run.rights(&asked, rights);
        let done = run.run(&asked, &mut |_| {});
        assert!(!folder.join("out").exists(), "{args}: {}", done.text);
    }
    // The same line writes there for an agent that holds write.
    let done = run.run_given(
        &call(&line, serde_json::json!({"write": [at]})),
        &mut |_| {},
    );
    assert!(folder.join("out").exists(), "{}", done.text);
    Ok(())
}

/// A work folder that is gone is lost before the command, which still runs.
#[test]
fn a_work_folder_that_is_gone_is_lost_and_the_command_runs() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("work-gone")?;
    let kept = Dir::new("run-work-kept").map_err(|e| e.to_string())?;
    let kept = std::fs::canonicalize(&kept).map_err(|e| e.to_string())?;
    let gone = run.tree.with_file_name("run-work-never-there");
    let folders = [gone.display().to_string(), kept.display().to_string()];
    run.work.set(&folders);
    let line = format!("echo x > {}/out", kept.display());
    let done = run.run_given(
        &call(&line, serde_json::json!({"write": true})),
        &mut |_| {},
    );
    assert!(kept.join("out").exists(), "{}", done.text);
    assert!(
        done.text.contains("no longer a work folder"),
        "{}",
        done.text
    );
    assert_eq!(run.work.lost(), [gone.display().to_string()]);
    assert_eq!(run.work.list(), [kept]);
    Ok(())
}
