//! #1193: `/rewind` writes a `cut` line to the session ledger and clears
//! `satisfied` so reads (`saw:file.read:`) and skill loads (`saw:skill:`)
//! taken out of the conversation are no longer credit.
use super::skills::with_skills;
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, Released},
    mock::{Canned, MemoryJournal, MockTools, Reply, ScriptedModel},
    port::{Model, ModelStep},
    tool::Coverage,
};

#[derive(Default)]
struct Rewindable(ScriptedModel);

impl Model for Rewindable {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.0.next(agent, released)
    }

    fn rewind(&mut self, agent: AgentId, passed: usize) -> bool {
        self.0.rewind(agent, passed)
    }
}

fn settle_driver(
    driver: &mut Driver,
    engine: &mut Engine,
    model: &mut Rewindable,
    policy: &mut CorePolicy,
    tools: &MockTools,
    journal: &mut MemoryJournal,
) {
    let mut ports = Ports {
        model,
        policy,
        tools,
        journal: Some(journal),
    };
    driver.settle(engine, &mut ports, 400);
}

#[test]
fn rewind_clears_saw_file_read_credit_via_ledger_cut() -> TestResult {
    let (_dir, at) = kb("rewind-read")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# Rust\n")?;
    std::fs::write(at.join("src/a.rs"), "fn a() {}\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s-rw-read", Some(1_800_000_000))?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = Rewindable::default();
    model.0.script(
        AgentId::MAIN,
        vec![
            vec![ModelStep::Call {
                tool: "read".into(),
                kind: Kind::Read,
                subject: "docs/rust.md".into(),
                args: String::new(),
            }],
            vec![ModelStep::Text("read it".into()), ModelStep::Done],
        ],
    );
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Reply {
                subject: "docs/rust.md",
                progress: &[],
                text: "# Rust\n",
                source: "docs/rust.md@worktree#L1-L1",
                coverage: Coverage::Whole,
            }],
        }],
    };
    let mut journal = MemoryJournal::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first".into(),
        blocks: Vec::new(),
    });
    settle_driver(
        &mut driver,
        &mut engine,
        &mut model,
        &mut policy,
        &tools,
        &mut journal,
    );
    let target = call(10, "read", Kind::Read, "src/a.rs");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &target).decision,
        Decision::Pass
    );

    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 0,
    });
    settle_driver(
        &mut driver,
        &mut engine,
        &mut model,
        &mut policy,
        &tools,
        &mut journal,
    );

    let ledger_path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger")?;
    let text = std::fs::read_to_string(&ledger_path)?;
    assert!(
        text.lines()
            .any(|l| l.contains("\"event\":\"cut\"") && l.contains("\"why\":\"rewind\"")),
        "expected rewind cut line in ledger: {text}"
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &target).decision,
        Decision::Deny,
        "read taken out by rewind must no longer satisfy saw:file.read:"
    );
    Ok(())
}

#[test]
fn rewind_clears_saw_skill_credit_and_satisfied_so_skill_reloads() -> TestResult {
    let (_dir, at) = with_skills("rewind-skill")?;
    let mut policy = CorePolicy::open(&at, &at, "s-rw-skill", Some(1_800_000_000))?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = Rewindable::default();
    model.0.script(
        AgentId::MAIN,
        vec![vec![ModelStep::Text("ok".into()), ModelStep::Done]],
    );
    let tools = MockTools { tools: vec![] };
    let mut journal = MemoryJournal::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first".into(),
        blocks: Vec::new(),
    });
    settle_driver(
        &mut driver,
        &mut engine,
        &mut model,
        &mut policy,
        &tools,
        &mut journal,
    );

    // First call triggers owed_skills (loads `notes` and marks `satisfied`).
    let target = call(1, "read", Kind::Read, "lib/b.rs");
    let first = ask(&mut policy, Site::PreTool, &target);
    assert_eq!(first.decision, Decision::Deny);
    assert!(
        first.reason.contains("owes the skill notes"),
        "{}",
        first.reason
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &target).decision,
        Decision::Pass
    );

    // Rewind to before prompt 0: ledger cut + `satisfied` cleared.
    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 0,
    });
    settle_driver(
        &mut driver,
        &mut engine,
        &mut model,
        &mut policy,
        &tools,
        &mut journal,
    );

    // After rewind, the rule is unmet again AND the host reloads the owed skill.
    let again = ask(&mut policy, Site::PreTool, &target);
    assert_eq!(again.decision, Decision::Deny);
    assert!(
        again.reason.contains("owes the skill notes") && !again.injected.is_empty(),
        "expected host to reload skill after rewind: {} (injected: {})",
        again.reason,
        again.injected.len()
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &target).decision,
        Decision::Pass
    );
    Ok(())
}
