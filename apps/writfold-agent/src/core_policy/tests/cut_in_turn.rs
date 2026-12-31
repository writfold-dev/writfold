//! Mid-turn context cuts over real CorePolicy (#1588):
//! - Under an open goal: goal note is put back after a cut inside a turn, and
//!   a cut between a passing `until` run and the stop leaves the goal reached
//!   (even when a loaded skill is put back at `post-compact`).
//! - An `edit` after a mid-turn cut behaves identically to after a post-turn
//!   cut (keeps the view and applies under #1584).
//! - At the second mark with a cut making no room: `pre-compact` is not asked
//!   again before the gap passes, no new ledger cut line is written, and a
//!   `saw:` requirement met in one request stays met in the next.
use super::*;
use crate::tools::{Edit, Read};
use writfold_harness::{
    did::Did,
    drive::{Driver, Ports},
    engine::Engine,
    event::{Cut, Digest, Event, Released, Used, View, Weight},
    mock::{Canned, MemoryJournal, MockTools, Reply, ScriptedModel},
    port::{Model, ModelStep, Tools},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    turn::Ended,
    wants::{Act, At, Places, Wants},
};
use writfold_harness_view::goal::{NOTE, Stated};
use writfold_kb::guard::ledger;

struct MidCutModel {
    inner: ScriptedModel,
    weight: Weight,
    cut_result: Cut,
}

impl MidCutModel {
    fn new(script: Vec<Vec<ModelStep>>, weight: Weight) -> Self {
        let mut inner = ScriptedModel::default();
        inner.script(AgentId::MAIN, script);
        Self {
            inner,
            weight,
            cut_result: Cut::Done {
                dropped: weight.dropped,
                kept: weight.keep,
                prompts: 1,
            },
        }
    }
}

impl Model for MidCutModel {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.inner.next(agent, released)
    }

    fn stage(&mut self, agent: AgentId, released: &[Released]) {
        self.inner.stage(agent, released);
    }

    fn weigh(&mut self, _: AgentId) -> Option<Weight> {
        Some(self.weight)
    }

    fn digest_request(&mut self, _: AgentId, _: usize, _: &str) -> Option<String> {
        Some("summarize".into())
    }

    fn digest(&mut self, _: AgentId, _: &str) -> Digest {
        Digest {
            text: Ok("mid-turn summary".into()),
            used: Some(Used::of(25)),
        }
    }

    fn cut(&mut self, _: AgentId, _: usize, _: usize, _: Option<&str>, _: bool) -> Cut {
        self.cut_result
    }
}

/// Everything in this test fixture lives in the work tree.
struct TreePlaces;

impl Places for TreePlaces {
    fn path(&self, _: AgentId, path: &str) -> (At, Vec<String>) {
        (At::Tree, vec![path.to_owned()])
    }
}

/// A real `read` + `edit` tool pair sharing `policy.seen`.
struct ReadEditTools {
    read: Read,
    edit: Edit,
}

impl Tools for ReadEditTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "edit" => Some(&self.edit),
            _ => None,
        }
    }

    fn places(&self) -> &dyn Places {
        &TreePlaces
    }
}

/// Canned `run` tool that exits 0 for the goal `until` command.
struct RunPass;

impl Tool for RunPass {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(Act::Run))
    }

    fn run(
        &self,
        _: &writfold_harness::tool::Call,
        _: &writfold_harness::claim::Claims<'_>,
        _: &mut dyn FnMut(&str),
    ) -> Outcome {
        Outcome {
            pictures: Vec::new(),
            did: vec![Did::Exit(Some(0))],
            status: Status::Ok,
            text: "ok\n".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

struct RunTools {
    run: RunPass,
}

impl Tools for RunTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        (name == "run").then_some(&self.run as &dyn Tool)
    }
}

#[test]
fn mid_turn_cut_under_open_goal_puts_back_note_and_keeps_until_reached() -> TestResult {
    let (_dir, at) = kb("goal-mid-cut")?;
    std::fs::create_dir_all(at.join(".writfold/skills"))?;
    std::fs::write(
        at.join(".writfold/skills/notes.toml"),
        "schema = \"writfold-skill/1\"\nid = \"notes\"\ninstructions = \"Keep notes.\"\n",
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s-goal", None)?;
    policy.operator_load("notes")?;
    policy.goal.set(
        Stated {
            words: "pass the check".into(),
            until: Some("true".into()),
            ..Stated::default()
        },
        false,
    );
    let step1 = vec![
        ModelStep::Usage(Used::of(1_200)),
        ModelStep::Call {
            tool: "run".into(),
            kind: Kind::Shell,
            subject: "true".into(),
            args: String::new(),
        },
        ModelStep::Done,
    ];
    let step2 = vec![ModelStep::Text("done".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = MidCutModel::new(vec![step1, step2], weight);
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    let (tools, mut journal, mut driver) = (
        RunTools { run: RunPass },
        MemoryJournal::default(),
        Driver::default(),
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "run check".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let views = driver.settle(&mut engine, &mut ports, 400);
    assert!(views.iter().any(|v| matches!(
        v,
        View::Compacted { cut, .. }
            if cut.inside && cut.rows.iter().any(|r| r == NOTE) && cut.rows.iter().any(|r| r == "skill:notes")
    )));
    assert!(views.iter().any(|v| matches!(
        v,
        View::TurnEnded {
            agent: AgentId::MAIN,
            how: Ended::Settled
        }
    )));
    assert!(
        policy.goal.open().is_none(),
        "goal must be reached at stop even after mid-turn cut reloaded skill"
    );
    Ok(())
}

fn settle_turn(
    policy: &mut CorePolicy,
    model: &mut MidCutModel,
    tools: &dyn Tools,
    marks: (u64, u64),
    prompt: &str,
) -> Vec<View> {
    let mut engine = Engine::new().0.with_compact(marks.0, marks.1);
    let (mut journal, mut driver) = (MemoryJournal::default(), Driver::default());
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt.into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model,
        policy,
        tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 800)
}

#[test]
fn edit_after_mid_turn_cut_matches_edit_after_post_turn_cut() -> TestResult {
    let (_dir, at) = kb("edit-mid-cut")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "rules\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s-edit", None)?;
    let tools = ReadEditTools {
        read: Read {
            pictures: Default::default(),
            tree: at.clone(),
            kb: at.clone(),
            trees: policy.trees.clone(),
            work: Default::default(),
            seen: policy.seen.clone(),
            pins: Default::default(),
            retained: Default::default(),
        },
        edit: Edit {
            tree: at.clone(),
            trees: policy.trees.clone(),
            work: Default::default(),
            kb: at.clone(),
            seen: policy.seen.clone(),
            undo: Default::default(),
        },
    };
    let step1 = vec![
        ModelStep::Usage(Used::of(1_200)),
        ModelStep::Call {
            tool: "read".into(),
            kind: Kind::Read,
            subject: "docs/rust.md".into(),
            args: "{}".into(),
        },
        ModelStep::Done,
    ];
    let step2 = vec![
        ModelStep::Call {
            tool: "edit".into(),
            kind: Kind::Write,
            subject: "docs/rust.md".into(),
            args: r#"{"before":"rules","after":"changed"}"#.into(),
        },
        ModelStep::Done,
    ];
    let step3 = vec![
        ModelStep::Text("applied as expected".into()),
        ModelStep::Done,
    ];
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = MidCutModel::new(vec![step1, step2, step3], weight);
    let views = settle_turn(&mut policy, &mut model, &tools, (1_000, 1_500), "edit docs");
    assert!(
        views
            .iter()
            .any(|v| matches!(v, View::Compacted { cut, .. } if cut.inside))
    );
    let edit_result = model.inner.seen.iter().find_map(|(_, row)| match row {
        Released::Result { outcome, .. } if outcome.text.contains("edited docs/rust.md") => {
            Some((outcome.status, &outcome.text))
        }
        _ => None,
    });
    assert!(
        edit_result.is_some_and(|(status, _)| status == Status::Ok),
        "edit after mid-turn cut must keep the view and apply (#1584): {edit_result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(at.join("docs/rust.md"))?,
        "changed\n"
    );
    Ok(())
}

#[test]
fn hard_only_no_room_spares_ledger_and_preserves_saw_requirement() -> TestResult {
    let (_dir, at) = kb("hard-spared")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "guidelines\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s-spare", None)?;
    let read_call = |path: &str| {
        vec![
            ModelStep::Usage(Used::of(2_000)),
            ModelStep::Call {
                tool: "read".into(),
                kind: Kind::Read,
                subject: path.into(),
                args: String::new(),
            },
            ModelStep::Done,
        ]
    };
    let weight = Weight {
        dropped: 1,
        keep: 2,
        dropped_chars: 400,
        room_left: Some(200_000),
    };
    let mut model = MidCutModel::new(
        vec![
            read_call("docs/rust.md"),
            read_call("docs/rust.md"),
            read_call("src/a.rs"),
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
        weight,
    );
    model.cut_result = Cut::Tiny;
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Reply {
                subject: "",
                progress: &[],
                text: "contents",
                source: "docs/rust.md",
                coverage: Coverage::Whole,
            }],
        }],
    };
    let views = settle_turn(&mut policy, &mut model, &tools, (1_000, 1_500), "go");
    let ledger_path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger")?;
    let cuts = ledger::read(&ledger_path)
        .lines
        .iter()
        .filter(|line| line.cut)
        .count();
    assert_eq!(
        cuts, 1,
        "only the gap-allowed try cut the ledger; forced tries spared it"
    );
    assert!(
        !views.iter().any(|v| matches!(
            v,
            View::Refused {
                site: Site::PreTool,
                ..
            }
        )),
        "saw:file.read:docs/rust.md stayed met for src/a.rs because ledger was spared"
    );
    Ok(())
}
