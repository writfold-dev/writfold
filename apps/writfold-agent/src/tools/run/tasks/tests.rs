//! A task from the model's call to its end, through the engine, the driver
//! and the journal's own file: a real sandboxed process, a scripted model.
use super::super::stops::Stops;
use super::{Host, Place, sandbox};
use crate::journal::FileJournal;
use std::sync::Arc;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, TaskFact, TaskOrder},
    id::AgentId,
    mock::{MockPolicy, ScriptedModel},
    port::{ModelStep, Tools},
    replay,
    tool::{Call, Kind, Tool},
};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

struct Only(Host);

impl Tools for Only {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        ["task", "run", "read"]
            .contains(&name)
            .then_some(&self.0 as &dyn Tool)
    }
    fn task_fact(&self, call: &Call) -> Option<Result<TaskFact, String>> {
        self.0.fact(call)
    }
    fn task(&self, order: &TaskOrder) -> Result<(), String> {
        self.0.order(order)
    }
    fn task_facts(&self) -> Vec<TaskFact> {
        self.0.facts()
    }
}

fn tree() -> Result<(Dir, std::path::PathBuf), String> {
    let at = Dir::new("tasks").map_err(|e| e.to_string())?;
    let init = std::process::Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .arg(at.path())
        .output()
        .map_err(|e| e.to_string())?;
    if !init.status.success() {
        return Err(format!("{init:?}"));
    }
    std::fs::create_dir_all(at.join("out")).map_err(|e| e.to_string())?;
    std::fs::write(at.join(".gitignore"), "out/\n").map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

fn host(tree: &std::path::Path) -> Host {
    let at = Place {
        tree: tree.to_owned(),
        trees: Default::default(),
        kb: tree.to_owned(),
        roots: Default::default(),
        session: "s1".into(),
        held: crate::tools::SESSION_GRANTS,
        stops: Arc::new(Stops::default()),
    };
    Host::new(at, true)
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> Vec<ModelStep> {
    vec![ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }]
}

/// What a session did: the results the model was given, and the engine.
fn session(
    tools: &Only,
    at: &std::path::Path,
    turns: Vec<Vec<ModelStep>>,
) -> Result<(String, Engine), String> {
    let mut journal = FileJournal::open(at).map_err(|why| why.to_string())?.0;
    let mut model = ScriptedModel::default();
    model.script(AgentId::MAIN, turns);
    let mut policy = MockPolicy::default();
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 400);
    let seen = format!("{:?}", model.seen);
    Ok((seen, engine))
}

/// Replay the first `lines` lines of the journal at `at`.
fn cut(dir: &Dir, at: &std::path::Path, lines: usize) -> Result<(Engine, bool), String> {
    let text = std::fs::read_to_string(at).map_err(|e| e.to_string())?;
    let kept: String = text.split_inclusive('\n').take(lines).collect();
    let started = kept.contains(r#""start""#);
    let copy = dir.join(format!("cut-{lines}.jsonl"));
    std::fs::write(&copy, kept).map_err(|e| e.to_string())?;
    let read = FileJournal::open(&copy).map_err(|why| why.to_string())?.1;
    let (engine, first) = Engine::new();
    let events = read.map(|read| read.events).unwrap_or_default();
    let (engine, _) = replay::replay_in(engine, first, events, &mut ScriptedModel::default());
    Ok((engine, started))
}

#[test]
fn a_task_runs_is_read_and_is_stopped_and_every_cut_of_its_journal_replays() -> TestResult {
    if !sandbox::available() {
        return Ok(());
    }
    let (dir, tree) = tree()?;
    let tools = Only(host(&tree));
    let command =
        "echo one; echo two > out/kept; touch src 2>/dev/null || echo read-only; sleep 30";
    let turns = vec![
        call(
            "run",
            Kind::Shell,
            command,
            r#"{"background":true,"write":true}"#,
        ),
        call("task", Kind::Read, "1", r#"{"do":"wait","seconds":20}"#),
        call("task", Kind::Read, "1", r#"{"do":"stop"}"#),
        vec![ModelStep::Done],
    ];
    let at = dir.join("s.jsonl");
    let (seen, engine) = session(&tools, &at, turns)?;
    for part in [
        "started: task 1",
        "writable: out/ (ignored by Git)",
        "one",
        "task 1: stopped",
    ] {
        assert!(seen.contains(part), "{part}: {seen}");
    }
    assert!(!tree.join("src").exists(), "a task wrote the tree");
    let [held] = engine.tasks() else {
        return Err(format!("{:?}", engine.tasks()));
    };
    assert!(held.task.told, "the stop's result is the telling: {held:?}");
    let lines = std::fs::read_to_string(&at)
        .map_err(|e| e.to_string())?
        .lines()
        .count();
    for n in 0..=lines {
        let (replayed, started) = cut(&dir, &at, n)?;
        assert_eq!(replayed.tasks().len(), usize::from(started), "cut at {n}");
        if n == lines {
            assert_eq!(replayed.tasks(), engine.tasks());
        }
        let mut resumed = replayed;
        for event in replay::close(&resumed) {
            resumed.step(event);
        }
        let running =
            (resumed.tasks().iter()).any(|held| writfold_core::native::task::takes(held.task));
        assert!(!running, "cut at {n}: {:?}", resumed.tasks());
    }
    Ok(())
}

#[test]
fn a_task_that_ends_by_itself_is_told_by_the_wait_and_read_by_lines() -> TestResult {
    if !sandbox::available() {
        return Ok(());
    }
    let (dir, tree) = tree()?;
    let tools = Only(host(&tree));
    // Two in one batch: the second waits for the engine's word on the first.
    let mut both = call(
        "run",
        Kind::Shell,
        "echo up; sleep 0.3; exit 3",
        r#"{"background":true}"#,
    );
    both.extend(call(
        "run",
        Kind::Shell,
        "sleep 30",
        r#"{"background":true}"#,
    ));
    let turns = vec![
        both,
        call("task", Kind::Read, "1", r#"{"do":"wait","seconds":20}"#),
        call("task", Kind::Read, "1", r#"{"do":"wait","seconds":20}"#),
        call("task", Kind::Read, "7", r#"{"do":"read"}"#),
        call("read", Kind::Read, "task:1", "L1-L1"),
        vec![ModelStep::Done],
    ];
    let (seen, engine) = session(&tools, &dir.join("s.jsonl"), turns)?;
    for part in [
        "started: task 1",
        "started: task 2",
        "up",
        "task 1: exit 3 · line 1",
        "task=1 state=running",
        "task=1 state=ended",
        "no task of that number",
        "1│up",
    ] {
        assert!(seen.contains(part), "{part}: {seen}");
    }
    let [first, second] = engine.tasks() else {
        return Err(format!("{:?}", engine.tasks()));
    };
    assert!(first.task.told, "{first:?}");
    assert!(
        writfold_core::native::task::takes(second.task),
        "{second:?}"
    );
    Ok(())
}

/// Nobody types: the worker's own loop, its step and then its rest, with the
/// session at rest between them.
struct Sitting {
    engine: Engine,
    driver: Driver,
    model: ScriptedModel,
    journal: FileJournal,
}

impl Sitting {
    fn open(at: &std::path::Path, turns: Vec<Vec<ModelStep>>) -> Result<Self, String> {
        let mut model = ScriptedModel::default();
        model.script(AgentId::MAIN, turns);
        let mut driver = Driver::default();
        driver.push(Event::SessionStart);
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
        });
        Ok(Self {
            engine: Engine::new().0,
            driver,
            model,
            journal: FileJournal::open(at).map_err(|why| why.to_string())?.0,
        })
    }

    /// Run for `ms`, or until the model has been given `until`.
    fn idle(&mut self, tools: &Only, ms: u64, occupied: bool, until: &str) -> String {
        let mut policy = MockPolicy::default();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        loop {
            let mut ports = Ports {
                model: &mut self.model,
                policy: &mut policy,
                tools,
                journal: Some(&mut self.journal),
            };
            if self.driver.pump(&mut self.engine, &mut ports).is_none() {
                crate::live::rest(&mut self.driver, &self.engine, occupied);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let seen = format!("{:?}", self.model.seen);
            let done = !until.is_empty() && seen.contains(until);
            if done || std::time::Instant::now() >= end {
                return seen;
            }
        }
    }
}

fn leave(command: &str) -> Vec<ModelStep> {
    call("run", Kind::Shell, command, r#"{"background":true}"#)
}

#[test]
fn an_end_while_nobody_types_wakes_one_turn_and_not_while_the_box_has_text() -> TestResult {
    if !sandbox::available() {
        return Ok(());
    }
    let (dir, tree) = tree()?;
    let tools = Only(host(&tree));
    let mut both = leave("echo a; sleep 0.4");
    both.extend(leave("sleep 0.4; exit 2"));
    let turns = vec![both, vec![ModelStep::Done], vec![ModelStep::Done]];
    let mut sitting = Sitting::open(&dir.join("s.jsonl"), turns)?;
    // Something is typed: both end, and nothing is asked of the model.
    let seen = sitting.idle(&tools, 2000, true, "");
    assert!(!seen.contains("ended: exit"), "woken over a draft: {seen}");
    let ended =
        (sitting.engine.tasks().iter()).all(|held| !writfold_core::native::task::takes(held.task));
    assert!(ended, "an idle session did not see the ends");
    // The box is empty: one wake, one note with both.
    let seen = sitting.idle(&tools, 10_000, false, "task 2 ended");
    assert!(seen.contains("task 1 ended: exit 0 after"), "{seen}");
    assert!(seen.contains("task 2 ended: exit 2 after"), "{seen}");
    let after = sitting.idle(&tools, 500, false, "");
    assert_eq!(after.matches("task 1 ended").count(), 1, "{after}");
    assert!(sitting.engine.tasks().iter().all(|held| held.task.told));
    Ok(())
}

#[test]
fn a_start_past_the_sessions_own_limit_names_what_runs() -> TestResult {
    if !sandbox::available() {
        return Ok(());
    }
    let (dir, tree) = tree()?;
    let tools = Only(host(&tree));
    tools.0.bound(&writfold_harness::standings::Tasks {
        session: 1,
        ..Default::default()
    });
    let turns = vec![leave("sleep 30"), leave("sleep 31"), vec![ModelStep::Done]];
    let (seen, engine) = session(&tools, &dir.join("s.jsonl"), turns)?;
    assert!(seen.contains("task 1: sleep 30\\nnext: stop one"), "{seen}");
    assert_eq!(engine.tasks().len(), 1);
    Ok(())
}
