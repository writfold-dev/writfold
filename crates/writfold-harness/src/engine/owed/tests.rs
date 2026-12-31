//! Owed steps allowed once by the operator (#1702): remembered across the
//! turn, across child-to-parent reporting, and across session resume until
//! their rule passes on its own.
use crate::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Answer, Event, Mode, View},
    id::{AgentId, RequestId},
    mock::{Canned, MockPolicy, MockTools, Owed as MockOwed, Reply, ScriptedModel},
    port::{Asked, ModelStep, Policy},
    site::{Origin, Ruling, Site, Verdict},
    tool::{Call, Coverage, Kind},
    turn::Ended,
};

mod more;

const MAIN: AgentId = AgentId::MAIN;

/// A policy that mimics Core's escalation: two denials of the same owed rule,
/// then `Ruling::Ask(Origin::Owed)` on the third attempt; read-only `met_for`.
struct EscalatingPolicy {
    inner: MockPolicy,
    denials: std::collections::BTreeMap<(AgentId, String), usize>,
}

impl EscalatingPolicy {
    fn new(owed: Vec<MockOwed>) -> Self {
        Self {
            inner: MockPolicy {
                owed,
                ..MockPolicy::default()
            },
            denials: Default::default(),
        }
    }
}

impl Policy for EscalatingPolicy {
    fn owes(&mut self, agent: AgentId) -> Option<Option<String>> {
        self.inner.owes(agent)
    }

    fn met_for(&mut self, agent: AgentId, call: &Call) -> Option<bool> {
        self.inner.met_for(agent, call)
    }

    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        let mut verdict = self.inner.consult(asked);
        if asked.site == Site::PreTool
            && verdict.decision == Ruling::Deny
            && let Some(call) = asked.call
        {
            let key = (asked.agent, format!("{} {}", call.tool, call.subject));
            let seen = self.denials.entry(key).or_insert(0);
            *seen = seen.saturating_add(1);
            if *seen >= 3 {
                verdict.decision = Ruling::Ask(Origin::Owed);
            }
        }
        verdict
    }
}

fn guide_rule() -> MockOwed {
    MockOwed {
        site: Site::PreTool,
        agent: None,
        kind: Some(Kind::Write),
        subject: "src/",
        until: "read docs/guide.md",
        reason: "read docs/guide.md first",
        fix: "read docs/guide.md",
        rule: None,
    }
}

fn tools() -> MockTools {
    MockTools {
        tools: vec![
            Canned {
                name: "edit",
                kind: Kind::Write,
                replies: vec![Reply {
                    subject: "",
                    progress: &[],
                    text: "edited",
                    source: "src/lib.rs",
                    coverage: Coverage::Whole,
                }],
            },
            Canned {
                name: "read",
                kind: Kind::Read,
                replies: vec![Reply {
                    subject: "",
                    progress: &[],
                    text: "guide text",
                    source: "docs/guide.md",
                    coverage: Coverage::Whole,
                }],
            },
        ],
    }
}

fn edit_call() -> ModelStep {
    ModelStep::Call {
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "src/lib.rs".into(),
        args: String::new(),
    }
}

fn read_guide() -> ModelStep {
    ModelStep::Call {
        tool: "read".into(),
        kind: Kind::Read,
        subject: "docs/guide.md".into(),
        args: String::new(),
    }
}

fn answer_open(engine: &Engine, driver: &mut Driver, answer: Answer) -> bool {
    let Some(open) = engine.asks.first() else {
        return false;
    };
    let request: RequestId = open.request;
    let digest = engine.digest.of(&open.call);
    driver.push(Event::OperatorAnswer {
        request,
        answer,
        words: 2,
        said: None,
        folders: false,
        digest,
    });
    true
}

fn drive_answering(
    engine: &mut Engine,
    driver: &mut Driver,
    ports: &mut Ports<'_>,
    answer: Answer,
) -> Vec<View> {
    let mut all = Vec::new();
    for _ in 0..200 {
        if let Some(views) = driver.pump(engine, ports) {
            all.extend(views);
        } else if !answer_open(engine, driver, answer) {
            break;
        }
    }
    all
}

fn last_end(views: &[View], agent: AgentId) -> Option<Ended> {
    views.iter().rev().find_map(|view| match view {
        View::TurnEnded { agent: who, how } if *who == agent => Some(*how),
        _ => None,
    })
}

fn last_owes(views: &[View], agent: AgentId) -> Option<Option<&str>> {
    views.iter().rev().find_map(|view| match view {
        View::Owes { agent: who, what } if *who == agent => Some(what.as_deref()),
        _ => None,
    })
}

#[test]
fn owed_step_allowed_once_ends_unsettled_in_confirm_auto_and_flow() {
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow] {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        model.script(
            MAIN,
            vec![
                vec![edit_call()],
                vec![edit_call()],
                vec![edit_call()],
                vec![ModelStep::Done],
            ],
        );
        let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
        let set = tools();
        let mut driver = Driver::default();
        driver.push(Event::Mode(mode));
        driver.push(Event::Prompt {
            agent: MAIN,
            text: "edit src".into(),
            blocks: Vec::new(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &set,
            journal: None,
        };
        let shown = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
        assert_eq!(last_end(&shown, MAIN), Some(Ended::Unsettled), "{mode:?}");
        assert_eq!(
            last_owes(&shown, MAIN),
            Some(Some("read docs/guide.md, allowed once by you")),
            "{mode:?}"
        );
    }
}

#[test]
fn owed_step_met_before_turn_end_settles_ordinarily() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![read_guide()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "edit then read".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let shown = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
    assert_eq!(last_end(&shown, MAIN), Some(Ended::Settled));
    assert_eq!(last_owes(&shown, MAIN), Some(None));
}

#[test]
fn owed_step_met_in_a_later_turn_clears_status_and_settles() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![ModelStep::Done],
            vec![read_guide()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "turn 1".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let turn1 = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
    assert_eq!(last_end(&turn1, MAIN), Some(Ended::Unsettled));
    assert_eq!(
        last_owes(&turn1, MAIN),
        Some(Some("read docs/guide.md, allowed once by you"))
    );

    driver.push(Event::Prompt {
        agent: MAIN,
        text: "turn 2".into(),
        blocks: Vec::new(),
    });
    let turn2 = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
    assert_eq!(last_end(&turn2, MAIN), Some(Ended::Settled));
    assert_eq!(last_owes(&turn2, MAIN), Some(None));
}

#[test]
fn refusing_owed_box_passes_nothing_and_ends_settled() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "edit src".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let shown = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Refuse);
    assert_eq!(last_end(&shown, MAIN), Some(Ended::Settled));
    assert!(engine.owed_settled(MAIN));
}

#[test]
fn without_operator_owed_step_is_refused_and_never_passed() {
    let (engine, _) = Engine::new();
    let mut engine = engine.without_operator();
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "headless".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let shown = driver.settle(&mut engine, &mut ports, 200);
    assert_eq!(last_end(&shown, MAIN), Some(Ended::Settled));
    assert!(engine.owed_settled(MAIN));
}
