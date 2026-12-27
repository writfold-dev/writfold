//! Running a call as the driver does, with the rights it gives.
use super::*;
use writfold_core::native::approval::Mode;
use writfold_harness::engine::Engine;
use writfold_harness::event::{Command, Event, Named, Recorded, Wanted};
use writfold_harness::site::Verdict;
use writfold_harness::tool::Allowed;
use writfold_harness::wants::{At, Unread};

/// What a session's main agent holds in these tests; the network is not
/// among it, so a test asks for it with the operator's yes.
pub(super) const SESSION_GRANTS: Grants = Grants {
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

/// The calls a test said yes to, by the tree of the tool that ran them.
static YES: std::sync::Mutex<std::collections::BTreeSet<(PathBuf, u64)>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// What the engine would dispatch `call` with: every effect when it was
/// answered or a standing let it pass, else what lies in the tree.
fn allowed(run: &Run, call: &Call, agent: Grants, answered: bool, passed: bool) -> Allowed {
    let wants = run.effects(call.agent, call, &Unread);
    let held = wants.map(|wants| wants.must).unwrap_or_default();
    let held = held
        .into_iter()
        .filter(|want| answered || passed || want.at == At::Tree);
    Allowed {
        held: held.collect(),
        dropped: Vec::new(),
        agent,
        answered,
        open: false,
        unasked: Vec::new(),
        judge: Default::default(),
    }
}

/// Every site `commands` wait on, passed, and those that follow.
fn passed(engine: &mut Engine, mut commands: Vec<Command>) -> Vec<Command> {
    let mut at = 0;
    while at < commands.len() {
        let next = match &commands[at] {
            Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } => Some(Event::Verdict {
                agent: *agent,
                site: *site,
                consult: *consult,
                call: call.as_ref().map(|call| call.id),
                verdict: Verdict::pass(),
            }),
            _ => None,
        };
        at += 1;
        if let Some(next) = next {
            commands.extend(engine.step(next));
        }
    }
    commands
}

/// What an engine in open dispatches `call` with; nothing, when it does not.
fn in_open(run: &Run, call: &Call) -> Allowed {
    let (mut engine, _) = Engine::new();
    let prompt = engine.step(Event::Prompt {
        agent: call.agent,
        text: "go".into(),
    });
    passed(&mut engine, prompt);
    engine.step(Event::AllowOpen { keep: false });
    engine.step(Event::Mode(Mode::Open));
    let wants = run.effects(call.agent, call, &Unread);
    let named = Named {
        tool: call.tool.clone(),
        kind: call.kind,
        subject: call.subject.clone(),
        args: call.args.clone(),
    };
    let wanted = Wanted::recorded(
        named,
        Recorded {
            net: call.net,
            shows: call.shows.clone(),
            commit: call.commit.clone(),
            wants: Some(wants.map(Box::new)),
            unread: false,
        },
    );
    let first = engine.step(Event::ModelCalls {
        agent: call.agent,
        calls: vec![wanted],
    });
    let dispatched = passed(&mut engine, first);
    let permit = dispatched.iter().find_map(|command| match command {
        Command::Dispatch { permit } => Some(permit.allowed().clone()),
        _ => None,
    });
    permit.unwrap_or_else(|| Allowed::host(Vec::new()))
}

/// Run a call as the driver does. A call the test approved is one the
/// operator said yes to.
pub(super) trait Given {
    fn approve(&self, call: &Call);
    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome;
    /// Run a call as the driver does in the open mode.
    fn run_open(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome;
}

impl Given for Run {
    fn approve(&self, call: &Call) {
        if let Ok(mut yes) = YES.lock() {
            yes.insert((self.tree.clone(), call.id.0));
        }
    }

    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let mine = (self.tree.clone(), call.id.0);
        let answered = YES.lock().is_ok_and(|mut yes| yes.remove(&mine));
        let allowed = allowed(self, call, SESSION_GRANTS, answered, false);
        crate::tools::tried(self, call, &allowed, progress)
    }

    fn run_open(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let open = in_open(self, call);
        crate::tools::tried(self, call, &open, progress)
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
    let grants = Grants {
        write: false,
        ..SESSION_GRANTS
    };
    // Passed, as a standing passes it.
    let passed = allowed(&run, &asked, grants, false, true);
    let done = crate::tools::tried(&run.inner, &asked, &passed, &mut |_| {});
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
    let grants = Grants {
        write: false,
        ..SESSION_GRANTS
    };
    for args in [
        serde_json::json!({}),
        serde_json::json!({"write": true, "why": "a test"}),
        serde_json::json!({"write": [at], "why": "a test"}),
    ] {
        let asked = call(&line, args.clone());
        let passed = allowed(&run, &asked, grants, false, true);
        let done = crate::tools::tried(&run.inner, &asked, &passed, &mut |_| {});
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
