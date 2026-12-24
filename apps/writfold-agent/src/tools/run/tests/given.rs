//! Running a call as the driver does, with the rights it gives.
use super::*;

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
            open: false,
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
        open: false,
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
