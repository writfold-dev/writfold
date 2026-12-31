//! The rows a context cut puts back (#1189), through the live worker: whose
//! a loaded skill is, and whether the conversation still holds it.
use super::*;
use crate::cancels::Cancels;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_harness::{
    event::{Cut, Released, Weight},
    mock::ScriptedModel,
    port::{Model, ModelStep},
    tool::Kind,
};

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The prompt whose request takes a while.
pub(super) const SLOW: &str = "take your time";

/// The sources of the notes the main agent was released, its prompts and
/// where each request ends, in order.
type Notes = Arc<Mutex<Vec<String>>>;

struct Cuttable(ScriptedModel, Notes);

impl Model for Cuttable {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        if let Ok(mut notes) = self.1.lock() {
            notes.extend(released.iter().filter_map(|row| match row {
                Released::Note { source, .. } if agent == AgentId::MAIN => Some(source.clone()),
                Released::Prompt { text, .. } if agent == AgentId::MAIN => {
                    Some(format!("prompt:{text}"))
                }
                _ => None,
            }));
            notes.push("request".to_owned());
        }
        let slow = |row: &Released| matches!(row, Released::Prompt { text, .. } if text == SLOW);
        if released.last().is_some_and(slow) {
            std::thread::sleep(Duration::from_millis(600));
        }
        self.0.next(agent, released)
    }

    fn weigh(&mut self, _: AgentId) -> Option<Weight> {
        Some(Weight {
            dropped: 1,
            keep: 8,
            ..Weight::default()
        })
    }

    fn cut(&mut self, _: AgentId, keep: usize, _: usize, _: Option<&str>, _: bool) -> Cut {
        Cut::Done {
            dropped: 1,
            kept: keep,
            prompts: 0,
        }
    }

    fn rewind(&mut self, _: AgentId, _: usize) -> bool {
        true
    }
}

pub(super) struct World {
    _dir: writfold_runtime::testdir::Dir,
    pub(super) at: PathBuf,
    run: String,
}

pub(super) fn world(name: &str) -> TestResult<World> {
    let dir = writfold_runtime::testdir::Dir::new(&format!("rows-{name}"))?;
    std::fs::create_dir_all(dir.join("kb/inventory/assets"))?;
    std::fs::create_dir_all(dir.join("kb/.writfold/skills"))?;
    for id in ["notes", "child"] {
        std::fs::write(
            dir.join(format!("kb/.writfold/skills/{id}.toml")),
            format!(
                "schema = \"writfold-skill/1\"\nid = \"{id}\"\ninstructions = \"Keep {id}.\\n\"\n"
            ),
        )?;
    }
    let at = std::fs::canonicalize(dir.join("kb"))?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-qm", "fixture"],
    ] {
        let status = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&at)
            .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
            .args(args)
            .status()?;
        assert!(status.success(), "git {args:?}");
    }
    let args = [
        "checkpoint",
        "--new-run",
        "--project",
        "p",
        "--task",
        "t",
        "--note",
        "n",
    ];
    let out = writfold_app::kb::main(&args.map(str::to_owned), at.clone());
    let run = (out.stdout.split_whitespace())
        .find(|word| word.starts_with("run-"))
        .ok_or_else(|| format!("no run: {}{}", out.stdout, out.stderr))?
        .to_owned();
    Ok(World { _dir: dir, at, run })
}

/// One sitting of session `s` with these scripts.
pub(super) struct Sitting {
    pub(super) live: Live,
    notes: Notes,
}

pub(super) fn session(world: &World) -> Where {
    Where {
        kb: world.at.clone(),
        run: world.run.clone(),
        cwd: world.at.clone(),
        session: "s".into(),
        clock: Some(1_800_000_000),
        instructions: false,
        work: Vec::new(),
        no_kept: false,
        mode: None,
        settings: None,
    }
}

pub(super) fn sit(world: &World, scripts: Vec<(u32, Vec<Vec<ModelStep>>)>) -> TestResult<Sitting> {
    let at = session(world);
    let notes = Notes::default();
    let mut model = ScriptedModel::default();
    for (agent, script) in scripts {
        model.script(AgentId(agent), script);
    }
    let seen = notes.clone();
    let make: Make = Box::new(move |_| {
        Ok((
            Box::new(Cuttable(model, seen)) as Box<dyn Model>,
            Arc::new(Cancels::default()),
        ))
    });
    let live = Live::spawn(at, make, 0, &Default::default())?;
    // The first batch is what a resume shows again, none of it new.
    live.views.recv_timeout(Duration::from_secs(60))?;
    Ok(Sitting { live, notes })
}

impl Sitting {
    /// Send, and wait for the view that says it was done.
    fn send(&self, msg: Msg, done: impl Fn(&View) -> bool) -> TestResult<View> {
        self.live
            .to
            .send(msg)
            .map_err(|gone| format!("the session is gone: {gone}"))?;
        loop {
            let views = self.live.views.recv_timeout(Duration::from_secs(60))?;
            if let Some(view) = views.into_iter().find(&done) {
                return Ok(view);
            }
        }
    }

    pub(super) fn prompt(&self, text: &str) -> TestResult {
        let event = Event::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
            blocks: Vec::new(),
        };
        self.send(
            Msg::Event(event),
            |view| matches!(view, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN),
        )?;
        Ok(())
    }

    fn load(&self, id: &str) -> TestResult<View> {
        self.send(Msg::Load(id.into()), |view| {
            matches!(view, View::Loaded { .. } | View::Notice { .. })
        })
    }

    fn rewind(&self, keep: usize) -> TestResult {
        let event = Event::Rewind {
            agent: AgentId::MAIN,
            keep,
        };
        self.send(Msg::Event(event), |view| {
            matches!(view, View::Rewound { .. })
        })?;
        Ok(())
    }

    /// Cut, say one more thing, and the skills the main agent was given
    /// after the cut.
    fn cut(&self) -> TestResult<Vec<String>> {
        let before = self.notes.lock().map_err(|held| held.to_string())?.len();
        let event = Event::Compact { asked: None };
        self.send(Msg::Event(event), |view| {
            matches!(view, View::Compacted { .. })
        })?;
        self.prompt("after the cut")?;
        let notes = self.notes.lock().map_err(|held| held.to_string())?;
        Ok((notes.iter().skip(before))
            .filter(|source| source.starts_with("skill:"))
            .cloned()
            .collect())
    }

    /// The sources of what the main agent was given so far.
    pub(super) fn given(&self) -> TestResult<Vec<String>> {
        let notes = self.notes.lock().map_err(|held| held.to_string())?;
        Ok(notes.clone())
    }

    pub(super) fn over(self) -> TestResult {
        self.live.finish()?;
        Ok(())
    }
}

pub(super) fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> Vec<ModelStep> {
    vec![
        ModelStep::Call {
            tool: tool.into(),
            kind,
            subject: subject.into(),
            args: args.into(),
        },
        ModelStep::Done,
    ]
}

pub(super) fn said(text: &str) -> Vec<ModelStep> {
    vec![ModelStep::Text(text.into()), ModelStep::Done]
}

pub(super) fn skill(id: &str) -> Vec<ModelStep> {
    call("skill", Kind::Skill, id, "")
}

/// Who the ledger says loaded `id`, a line each.
fn actors(at: &Path, id: &str) -> TestResult<Vec<String>> {
    let ledger = std::fs::read_to_string(at.join(".git/writfold/sessions/s.jsonl"))?;
    Ok((ledger.lines())
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|line| line["kind"] == "skill" && line["subject"] == id)
        .map(|line| line["actor"].as_str().unwrap_or_default().to_owned())
        .collect())
}

/// Main spawns a child, which loads a skill of its own.
fn handed_on() -> Vec<(u32, Vec<Vec<ModelStep>>)> {
    vec![
        (
            0,
            vec![call("spawn", Kind::Spawn, "alpha", "load it"), said("ok")],
        ),
        (1, vec![skill("child"), said("loaded")]),
    ]
}

#[test]
fn a_cut_of_the_main_agent_does_not_put_back_a_subagents_skill() -> TestResult {
    let world = world("own")?;
    let sitting = sit(&world, handed_on())?;
    sitting.prompt("hand it on")?;
    assert_eq!(
        actors(&world.at, "child")?,
        ["main/alpha"],
        "the child loaded it"
    );
    assert_eq!(sitting.cut()?, Vec::<String>::new());
    sitting.over()
}

#[test]
fn a_cut_writes_no_load_for_an_agent_that_did_not_make_it() -> TestResult {
    let world = world("actor")?;
    let sitting = sit(&world, handed_on())?;
    sitting.prompt("hand it on")?;
    sitting.cut()?;
    assert_eq!(actors(&world.at, "child")?, ["main/alpha"]);
    sitting.over()
}

/// `notes` is loaded before the second prompt and `child` in its turn.
fn two_loads(world: &World) -> TestResult<Sitting> {
    let sitting = sit(
        world,
        vec![(0, vec![said("one"), skill("child"), said("two")])],
    )?;
    sitting.prompt("one")?;
    sitting.load("notes")?;
    sitting.prompt("two")?;
    Ok(sitting)
}

#[test]
fn a_rewind_takes_back_what_was_loaded_after_its_point() -> TestResult {
    let world = world("rewind")?;
    let sitting = two_loads(&world)?;
    sitting.rewind(1)?;
    assert_eq!(sitting.cut()?, ["skill:notes"]);
    sitting.over()
}

#[test]
fn a_cut_after_a_resume_puts_back_what_was_loaded_before_it() -> TestResult {
    let world = world("resume")?;
    two_loads(&world)?.over()?;
    let sitting = sit(&world, Vec::new())?;
    assert_eq!(sitting.cut()?, ["skill:child", "skill:notes"]);
    sitting.over()
}

#[test]
fn a_resume_does_not_bring_back_what_a_rewind_took() -> TestResult {
    let world = world("rewound-resume")?;
    let sitting = two_loads(&world)?;
    sitting.rewind(1)?;
    sitting.over()?;
    let sitting = sit(&world, Vec::new())?;
    assert_eq!(sitting.cut()?, ["skill:notes"]);
    sitting.over()
}

#[test]
fn a_resumed_session_does_not_load_a_held_skill_again() -> TestResult {
    let world = world("held")?;
    let sitting = sit(&world, Vec::new())?;
    sitting.load("notes")?;
    sitting.prompt("one")?;
    sitting.over()?;
    let sitting = sit(&world, Vec::new())?;
    let answer = sitting.load("notes")?;
    assert!(
        matches!(&answer, View::Notice { text, .. } if text.contains("already in the conversation")),
        "{answer:?}"
    );
    sitting.over()
}
