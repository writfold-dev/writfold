//! End-to-end #1702 test through real `CorePolicy`, `Engine`, `Driver`, and
//! `Scene`: an owed step allowed once ends the turn unsettled with work owed
//! in the scene and status line, and clears once the requirement is met.
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Answer, Command, Event, View},
    mock::{Canned, MockTools, Reply, ScriptedModel},
    port::ModelStep,
};
use writfold_harness_view::scene::Scene;

fn read_step(path: &str) -> ModelStep {
    ModelStep::Call {
        tool: "read".into(),
        kind: Kind::Read,
        subject: path.into(),
        args: String::new(),
    }
}

fn drive_answering(
    engine: &mut Engine,
    driver: &mut Driver,
    ports: &mut Ports<'_>,
    scene: &mut Scene,
) -> Option<Ended> {
    let mut views = Vec::new();
    for _ in 0..200 {
        if let Some(batch) = driver.pump(engine, ports) {
            batch.iter().for_each(|view| scene.apply(view));
            views.extend(batch);
        } else if let Some(open) = scene.asks.first() {
            driver.push(Event::OperatorAnswer {
                request: open.request,
                answer: Answer::Once,
                words: 2,
                said: None,
                folders: false,
                digest: open.detail.digest.clone(),
            });
        } else {
            break;
        }
    }
    views.iter().rev().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    })
}

#[test]
fn core_policy_owed_step_allowed_once_ends_unsettled_and_clears_when_met() -> TestResult {
    let (_dir, canon) = kb("owed-once")?;
    std::fs::create_dir_all(canon.join("docs"))?;
    std::fs::write(canon.join("docs/rust.md"), "# rust guide\n")?;
    let mut policy = CorePolicy::open(&canon, &canon, "sess-owed-once", Some(1_700_000_000))?;
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Reply {
                subject: "",
                progress: &[],
                text: "content",
                source: "docs/rust.md",
                coverage: Coverage::Whole,
            }],
        }],
    };
    let (mut engine, opening) = Engine::new();
    let mut scene = Scene::default();
    for cmd in opening {
        if let Command::Show(view) = cmd {
            scene.apply(&view);
        }
    }
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![read_step("src/a.rs")],
            vec![read_step("src/a.rs")],
            vec![read_step("src/a.rs")],
            vec![ModelStep::Done],
            vec![read_step("docs/rust.md")],
            vec![ModelStep::Done],
        ],
    );
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "read src".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    assert_eq!(
        drive_answering(&mut engine, &mut driver, &mut ports, &mut scene),
        Some(Ended::Unsettled)
    );
    let owes = scene.owes(AgentId::MAIN).unwrap_or_default();
    assert!(owes.contains("allowed once by you"), "owes: {owes:?}");
    let row = scene
        .agents
        .iter()
        .find(|row| row.agent == AgentId::MAIN)
        .ok_or("missing main row")?;
    assert!(
        row.status.contains("ended with work owed"),
        "{}",
        row.status
    );

    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "read the guide now".into(),
        blocks: Vec::new(),
    });
    assert_eq!(
        drive_answering(&mut engine, &mut driver, &mut ports, &mut scene),
        Some(Ended::Settled)
    );
    assert_eq!(scene.owes(AgentId::MAIN), None);
    Ok(())
}
