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

/// Turn one reads `first`; the operator rewinds past it; turn two reads
/// `second`. What the model was given in each turn.
fn rewound(at: &std::path::Path, first: &str, second: &str) -> TestResult<(String, String)> {
    let mut policy = CorePolicy::open(at, at, "s1", Some(1_800_000_000))?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![read(first), said(), read(second), said()],
    );
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![reply("docs/rust.md"), reply("src/a.rs"), reply("lib/b.rs")],
        }],
    };
    let mut journal = MemoryJournal::default();
    let mut turns = Vec::new();
    for (event, text) in [(Some(Event::SessionStart), "one"), (None, "two")] {
        let from = model.seen.len();
        if let Some(event) = event {
            driver.push(event);
        } else {
            driver.push(Event::Rewind {
                agent: AgentId::MAIN,
                keep: 0,
            });
        }
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 400);
        turns.push(format!("{:?}", &model.seen[from..]));
    }
    assert_eq!(model.rewound, [(AgentId::MAIN, 0)], "the rewind was done");
    Ok((turns.remove(0), turns.remove(0)))
}

#[test]
fn a_read_a_rewind_took_away_meets_no_rule() -> TestResult {
    let (_dir, at) = kb("rewind-read")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "rules\n")?;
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
