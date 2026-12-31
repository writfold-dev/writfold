//! The model-request site as the driver runs it (#454): each request is
//! assembled first, the policy sees its exact bytes, and a request the
//! policy does not pass is never sent.
use super::{Driver, Ports};
use crate::{
    engine::Engine,
    event::{Event, Released, View},
    id::AgentId,
    mock::demo,
    port::{Asked, Model, ModelStep, Policy},
    site::{Site, Verdict},
};

/// A model with a wire: it assembles bytes and sends the same bytes.
#[derive(Default)]
struct Wire {
    assembled: Vec<String>,
    sent: Vec<String>,
    forgot: usize,
    held: Option<String>,
}

impl Model for Wire {
    fn assemble(&mut self, _agent: AgentId, released: &[Released]) -> Option<String> {
        let bytes = format!(
            "request #{} of {} rows",
            self.assembled.len() + 1,
            released.len()
        );
        self.assembled.push(bytes.clone());
        self.held = Some(bytes.clone());
        Some(bytes)
    }

    fn forget(&mut self, _agent: AgentId) {
        self.forgot += 1;
        self.held = None;
    }

    fn next(&mut self, _agent: AgentId, _released: &[Released]) -> Vec<ModelStep> {
        self.sent.extend(self.held.take());
        vec![ModelStep::Done]
    }
}

/// A policy that keeps the bytes it was shown at the site and refuses
/// when told to.
#[derive(Default)]
struct Watch {
    shown: Vec<String>,
    refuse: bool,
}

impl Policy for Watch {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        if asked.site != Site::ModelRequest {
            return Verdict::pass();
        }
        self.shown.extend(asked.said.map(str::to_owned));
        if self.refuse {
            return Verdict::deny("the ledger is full", "free the disk");
        }
        Verdict::recorded("ledger:model-request")
    }
}

fn run(model: &mut Wire, policy: &mut Watch) -> Vec<View> {
    let (mut engine, _) = Engine::new();
    let tools = demo::tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model,
        policy,
        tools: &tools,
        journal: None,
    };
    driver.settle(&mut engine, &mut ports, 1_000)
}

#[test]
fn the_site_sees_the_bytes_that_are_then_sent() {
    let (mut model, mut policy) = (Wire::default(), Watch::default());
    run(&mut model, &mut policy);
    assert_eq!(policy.shown, model.assembled);
    assert_eq!(model.sent, model.assembled);
    assert!(!model.sent.is_empty());
    assert_eq!(model.forgot, 0);
}

#[test]
fn a_request_the_site_does_not_pass_is_never_sent_and_its_turn_fails() {
    let (mut model, mut policy) = (
        Wire::default(),
        Watch {
            refuse: true,
            ..Watch::default()
        },
    );
    let shown = run(&mut model, &mut policy);
    assert!(model.sent.is_empty(), "{:?}", model.sent);
    assert_eq!(model.forgot, 1);
    let said = format!("{shown:?}");
    assert!(
        said.contains("the model-request site held the request"),
        "{said}"
    );
    assert!(
        said.contains("the ledger is full") && said.contains("free the disk"),
        "{said}"
    );
}

/// Both children finish together. One owes another request at stop; the
/// other's report is refused before the driver sends that request (#1850).
#[test]
fn a_refused_report_stops_a_siblings_queued_request() {
    use crate::{tool::Kind, turn::Ended};

    struct Refuse;
    impl Policy for Refuse {
        fn consult(&mut self, asked: Asked<'_>) -> Verdict {
            match asked.site {
                Site::Stop if asked.agent == AgentId(1) => Verdict::deny("no tests", "run them"),
                Site::SubagentReturn => Verdict::deny("no sources", "cite them"),
                _ => Verdict::pass(),
            }
        }
    }

    struct Fleet(Vec<AgentId>);
    impl Model for Fleet {
        fn next(&mut self, agent: AgentId, _: &[Released]) -> Vec<ModelStep> {
            self.0.push(agent);
            if agent != AgentId::MAIN {
                return vec![ModelStep::Done];
            }
            let spawn = |name: &str| ModelStep::Call {
                tool: "spawn".into(),
                kind: Kind::Spawn,
                subject: name.into(),
                args: "look".into(),
            };
            vec![spawn("one"), spawn("two")]
        }
    }

    let mut model = Fleet(Vec::new());
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut Refuse,
        tools: &demo::tools(),
        journal: None,
    };
    let shown = driver.settle(&mut engine, &mut ports, 100);
    assert!(driver.idle());
    assert!(
        shown.iter().any(|view| matches!(view,
            View::Usage { agent: AgentId(1), spent, .. } if spent.requests == 2
        )),
        "no continuation queued: {shown:?}"
    );
    assert!(shown.iter().any(|view| matches!(
        view,
        View::Refused {
            site: Site::SubagentReturn,
            ..
        }
    )));
    assert!(
        shown.iter().any(|view| matches!(
            view,
            View::TurnEnded {
                agent: AgentId(1),
                how: Ended::Interrupted
            }
        )),
        "the sibling did not stop: {shown:?}"
    );
    assert_eq!(model.0, [AgentId::MAIN, AgentId(1), AgentId(2)]);
}
