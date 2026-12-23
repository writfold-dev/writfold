//! A context cut through the engine, the driver and Core's policy (#466):
//! the rows the session start injected are put back after the cut.
use super::skills::with_skills;
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Cut, Event, Released, Weight},
    mock::{MemoryJournal, MockTools, ScriptedModel},
    port::{Journal, Model, ModelStep},
};

/// A scripted model that can be cut, and remembers what it was told.
#[derive(Default)]
struct Cuttable(ScriptedModel);

impl Model for Cuttable {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.0.next(agent, released)
    }

    fn weigh(&mut self, _: AgentId) -> Option<Weight> {
        Some(Weight {
            dropped: 1,
            keep: 8,
        })
    }

    fn cut(&mut self, _: AgentId, keep: usize, _: usize, _: Option<&str>) -> Cut {
        Cut::Done {
            dropped: 1,
            kept: keep,
            prompts: 0,
        }
    }
}

fn notes(model: &Cuttable) -> Vec<String> {
    (model.0.seen.iter())
        .filter_map(|(_, row)| match row {
            Released::Note { source, .. } => Some(source.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_start_packet_is_put_back_after_a_real_cut_and_not_before() -> TestResult {
    let (_dir, at) = kb("cuts")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = Cuttable::default();
    model.0.script(
        AgentId::MAIN,
        vec![vec![ModelStep::Text("one".into()), ModelStep::Done]],
    );
    let (tools, mut journal) = (MockTools { tools: vec![] }, MemoryJournal::default());
    let mut step = |driver: &mut Driver, model: &mut Cuttable| {
        let mut ports = Ports {
            model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 400)
    };
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first".into(),
    });
    step(&mut driver, &mut model);
    assert_eq!(notes(&model), ["session-start"], "the packet came once");
    driver.push(Event::Compact { asked: None });
    step(&mut driver, &mut model);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "second".into(),
    });
    step(&mut driver, &mut model);
    assert_eq!(
        notes(&model),
        ["session-start", "session-start"],
        "the cut put the required row back, once"
    );
    Ok(())
}

/// A skill loaded before a session was closed is in the conversation the
/// resumed session holds, so a cut puts it back (#868). A child's own load
/// is not the main conversation's.
#[test]
fn a_cut_after_a_resume_puts_the_loaded_skills_back_once() -> TestResult {
    let (_dir, at) = with_skills("cuts-resume")?;
    let session = "s-resume";
    std::fs::write(
        at.join(".writfold/skills/child.toml"),
        "schema = \"writfold-skill/1\"\nid = \"child\"\ninstructions = \"Child only.\\n\"\n",
    )?;
    let consult = |policy: &mut CorePolicy, site| {
        policy.consult(Asked {
            site,
            agent: AgentId::MAIN,
            call: None,
            outcome: None,
            said: None,
        })
    };
    // The first sitting: the start, and a load.
    let mut first = CorePolicy::open(&at, &at, session, Some(1_800_000_000))?;
    consult(&mut first, Site::SessionStart);
    first.operator_load("notes")?;
    first.record_load(1, "child")?;
    let git_dir = (first.ws.repo.as_ref()).ok_or("no repo")?.git_dir.clone();
    let path = crate::journal::path(&git_dir, session);
    let (mut journal, _) =
        crate::journal::FileJournal::open(&path).map_err(|why| why.to_string())?;
    journal.applied(&Event::SessionStart)?;
    drop(journal);
    drop(first);
    // The second: resumed, then cut.
    let mut policy = CorePolicy::open(&at, &at, session, Some(1_800_000_100))?;
    let (mut driver, mut model) = (Driver::default(), ScriptedModel::default());
    let mut out = Vec::new();
    crate::session::journaled(
        &mut policy,
        session,
        &mut driver,
        (&mut model, &mut out, true),
    )?;
    consult(&mut policy, Site::SessionStart);
    let cut = consult(&mut policy, Site::PostCompact);
    let sources: Vec<&str> = (cut.injected.iter())
        .map(|row| row.source.as_str())
        .collect();
    assert_eq!(sources, ["session-start", "skill:notes"]);
    let skill = cut.injected.last().ok_or("no row")?;
    assert!(skill.text.contains("Keep notes."), "{}", skill.text);
    Ok(())
}
