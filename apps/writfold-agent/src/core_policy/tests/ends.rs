//! Drafts at the ends of a session, reached through the engine and the
//! driver with Core's policy, not by calling the policy's sites (#467).
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, View},
    mock::{MemoryJournal, MockTools, ScriptedModel},
};

fn drafted(policy: &CorePolicy) -> TestResult<Option<Value>> {
    let git = (policy.ws.repo.as_ref()).ok_or("no repository")?;
    let path = writfold_kb::draft::path(&git.git_dir.join("writfold"), "s1")?;
    Ok(std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok()))
}

/// Every file of the KB outside Git's own directory, with its bytes.
fn records(at: &Path) -> TestResult<Vec<(PathBuf, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut stack = vec![at.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push((path.clone(), std::fs::read(path)?));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn run(policy: &mut CorePolicy, driver: &mut Driver, engine: &mut Engine) -> Vec<View> {
    let (mut model, mut journal) = (ScriptedModel::default(), MemoryJournal::default());
    model.weight = Some(writfold_harness::event::Weight {
        dropped: 1,
        keep: 1,
        ..Default::default()
    });
    let tools = MockTools { tools: vec![] };
    let mut ports = Ports {
        model: &mut model,
        policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(engine, &mut ports, 400)
}

#[test]
fn a_context_cut_in_a_session_writes_the_draft_and_no_checkpoint() -> TestResult {
    let (_dir, at) = kb("ends-cut")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let before = records(&at)?;
    assert!(drafted(&policy)?.is_none());
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::Compact { asked: None });
    run(&mut policy, &mut driver, &mut engine);
    let draft = drafted(&policy)?.ok_or("the cut left no draft")?;
    assert!(draft.get("place").is_some(), "{draft}");
    // A draft is a note kept beside the index, never a checkpoint.
    assert_eq!(records(&at)?, before, "the KB's own files changed");
    assert!(
        !records(&at)?
            .iter()
            .any(|(path, _)| path.ends_with("checkpoint.md"))
    );
    Ok(())
}

#[test]
fn an_interrupted_turn_ends_the_session_with_an_interrupted_draft() -> TestResult {
    let (_dir, at) = kb("ends-interrupt")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    // An earlier turn settled, so the session has a draft to end.
    let earlier = policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some("Earlier."),
    });
    assert_eq!(earlier.decision, Decision::Pass);
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    driver.push(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    let views = run(&mut policy, &mut driver, &mut engine);
    let how = views.iter().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    });
    assert_eq!(how, Some(Ended::Interrupted), "{views:?}");
    // The session closes through its own site, as the live loop does.
    driver.push(Event::SessionEnd { how });
    let closing = run(&mut policy, &mut driver, &mut engine);
    let draft = drafted(&policy)?.ok_or("the session left no draft")?;
    assert_eq!(draft["ended"], "interrupted", "{closing:?}");
    assert_eq!(draft["last_message"], "Earlier.");
    Ok(())
}

#[test]
fn an_interrupt_before_any_stop_or_cut_still_leaves_the_draft() -> TestResult {
    let (_dir, at) = kb("ends-first")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert!(drafted(&policy)?.is_none());
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    driver.push(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    run(&mut policy, &mut driver, &mut engine);
    driver.push(Event::SessionEnd {
        how: Some(Ended::Interrupted),
    });
    let closing = run(&mut policy, &mut driver, &mut engine);
    assert!(
        !closing
            .iter()
            .any(|view| matches!(view, View::Refused { .. })),
        "{closing:?}"
    );
    let draft = drafted(&policy)?.ok_or("an interrupted session left no draft")?;
    assert_eq!(draft["ended"], "interrupted");
    Ok(())
}
