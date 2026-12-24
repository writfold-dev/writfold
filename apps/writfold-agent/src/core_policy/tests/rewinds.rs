//! #1193: what a rewind takes out of the conversation, through the engine,
//! the driver and Core's policy.
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::Event,
    mock::{Canned, MemoryJournal, MockTools, Reply, ScriptedModel},
    port::ModelStep,
    tool::Coverage,
};

fn read(path: &str) -> Vec<ModelStep> {
    vec![
        ModelStep::Call {
            tool: "read".into(),
            kind: Kind::Read,
            subject: path.into(),
            args: path.into(),
        },
        ModelStep::Done,
    ]
}

fn said() -> Vec<ModelStep> {
    vec![ModelStep::Text("ok".into()), ModelStep::Done]
}

fn reply(subject: &'static str) -> Reply {
    Reply {
        subject,
        progress: &[],
        text: "THE-CONTENTS",
        source: "read",
        coverage: Coverage::Whole,
    }
}

/// A session over the KB at `at`: a scripted model whose turns are one
/// call each, and canned reads.
struct Session {
    policy: CorePolicy,
    engine: Engine,
    driver: Driver,
    model: ScriptedModel,
    journal: MemoryJournal,
}

impl Session {
    fn open(at: &std::path::Path, turns: &[&str]) -> TestResult<Self> {
        let mut model = ScriptedModel::default();
        let script = turns.iter().flat_map(|path| [read(path), said()]);
        model.script(AgentId::MAIN, script.collect());
        let mut driver = Driver::default();
        driver.push(Event::SessionStart);
        Ok(Session {
            policy: CorePolicy::open(at, at, "s1", Some(1_800_000_000))?,
            engine: Engine::new().0,
            driver,
            model,
            journal: MemoryJournal::default(),
        })
    }

    /// Push `event` and run until nothing is left: what was shown.
    fn step(&mut self, event: Event) -> String {
        let tools = MockTools {
            tools: vec![
                Canned {
                    name: "read",
                    kind: Kind::Read,
                    replies: vec![reply("docs/rust.md"), reply("src/a.rs"), reply("lib/b.rs")],
                },
                Canned {
                    name: "shell",
                    kind: Kind::Shell,
                    replies: vec![reply("make")],
                },
            ],
        };
        self.driver.push(event);
        let mut ports = Ports {
            model: &mut self.model,
            policy: &mut self.policy,
            tools: &tools,
            journal: Some(&mut self.journal),
        };
        format!(
            "{:?}",
            self.driver.settle(&mut self.engine, &mut ports, 400)
        )
    }

    /// One turn: what the model was given in it.
    fn turn(&mut self) -> String {
        let from = self.model.seen.len();
        self.step(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
        });
        format!("{:?}", &self.model.seen[from..])
    }

    fn rewind(&mut self, keep: usize) -> String {
        self.step(Event::Rewind {
            agent: AgentId::MAIN,
            keep,
        })
    }

    fn ledger(&self) -> TestResult<String> {
        let path = ledger::path(&self.policy.ws, "s1").ok_or("no ledger path")?;
        Ok(std::fs::read_to_string(path)?)
    }
}

/// Turn one reads `first`; the operator rewinds past it; turn two reads
/// `second`. What the model was given in each turn.
fn rewound(at: &std::path::Path, first: &str, second: &str) -> TestResult<(String, String)> {
    let mut session = Session::open(at, &[first, second])?;
    let before = session.turn();
    session.rewind(0);
    assert_eq!(
        session.model.rewound,
        [(AgentId::MAIN, 0)],
        "the rewind was done"
    );
    Ok((before, session.turn()))
}

/// The fixture with the file `READ_FIRST` owes a read of.
fn with_rules(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "rules\n")?;
    Ok((dir, at))
}

#[test]
fn a_read_a_rewind_took_away_meets_no_rule() -> TestResult {
    let (_dir, at) = with_rules("rewind-read")?;
    let (_, after) = rewound(&at, "docs/rust.md", "src/a.rs")?;
    assert!(!after.contains("THE-CONTENTS"), "it ran: {after}");
    Ok(())
}

#[test]
fn a_skill_a_rewind_took_away_is_loaded_again() -> TestResult {
    let (_dir, at) = skills::with_skills("rewind-skill")?;
    let (before, after) = rewound(&at, "lib/b.rs", "lib/b.rs")?;
    assert!(before.contains("Keep notes."), "{before}");
    assert!(after.contains("Keep notes."), "not loaded again: {after}");
    Ok(())
}

#[test]
fn a_read_before_the_turn_rewound_to_is_still_credit() -> TestResult {
    let (_dir, at) = with_rules("rewind-kept")?;
    let mut session = Session::open(&at, &["docs/rust.md", "lib/b.rs", "src/a.rs"])?;
    session.turn();
    session.turn();
    session.rewind(1);
    let after = session.turn();
    assert!(after.contains("THE-CONTENTS"), "refused: {after}");
    Ok(())
}

#[test]
fn a_rewind_that_cannot_write_its_line_is_refused_and_changes_nothing() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, at) = with_rules("rewind-refused")?;
    let mut session = Session::open(&at, &["docs/rust.md", "src/a.rs"])?;
    session.turn();
    let path = ledger::path(&session.policy.ws, "s1").ok_or("no ledger path")?;
    let held = session.ledger()?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400))?;
    let shown = session.rewind(0);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    assert!(shown.contains("nothing was rewound"), "{shown}");
    assert!(shown.contains("next: make "), "{shown}");
    assert!(session.model.rewound.is_empty(), "the conversation was cut");
    assert_eq!(session.ledger()?, held, "the ledger changed");
    let after = session.turn();
    assert!(after.contains("THE-CONTENTS"), "credit was lost: {after}");
    Ok(())
}

/// The process dies with the line written and the conversation uncut: the
/// resumed one holds a read the ledger no longer counts, and owes it again.
#[test]
fn a_death_between_the_line_and_the_cut_leaves_more_owed() -> TestResult {
    let (_dir, at) = with_rules("rewind-death")?;
    let mut session = Session::open(&at, &["docs/rust.md"])?;
    session.turn();
    writfold_harness::port::Policy::rewinding(&mut session.policy, AgentId::MAIN, 0)?;
    let mut resumed = Session::open(&at, &["src/a.rs"])?;
    let after = resumed.turn();
    assert!(!after.contains("THE-CONTENTS"), "it ran: {after}");
    Ok(())
}

/// The tree keeps what a rewound turn did: a checkpoint is still owed.
#[test]
fn a_rewind_leaves_what_is_owed() -> TestResult {
    let (_dir, at) = kb("rewind-owed")?;
    std::fs::write(
        at.join(".writfold/guards/covered.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"covered\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"lib/**\"]\nrequire = [\"checkpoint.fresh\"]\naction = \"deny\"\n",
    )?;
    let mut session = Session::open(&at, &[])?;
    session.model.script(
        AgentId::MAIN,
        vec![
            vec![
                ModelStep::Call {
                    tool: "shell".into(),
                    kind: Kind::Shell,
                    subject: "make".into(),
                    args: "make".into(),
                },
                ModelStep::Done,
            ],
            said(),
            read("lib/b.rs"),
            said(),
        ],
    );
    let ran = session.turn();
    assert!(ran.contains("THE-CONTENTS"), "{ran}");
    session.rewind(0);
    let after = session.turn();
    assert!(!after.contains("THE-CONTENTS"), "nothing was owed: {after}");
    assert!(after.contains("checkpoint"), "{after}");
    Ok(())
}
