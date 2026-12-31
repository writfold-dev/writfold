//! A switch of mode is said to the model once, with its next request
//! (#1583).
use super::*;
use crate::{
    event::{Mode, Released},
    mock::{MemoryJournal, MockPolicy, MockTools},
    port::{Model, ModelStep},
};

/// A model that reads to its third request and records each note.
#[derive(Default)]
struct Reader {
    requests: u64,
    noted: Vec<(u64, String)>,
}

impl Model for Reader {
    fn next(&mut self, _agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.requests += 1;
        for one in released {
            if let Released::Note { source, text } = one
                && source == "mode"
            {
                self.noted.push((self.requests, text.clone()));
            }
        }
        if self.requests.is_multiple_of(3) {
            return vec![ModelStep::Text("done".into()), ModelStep::Done];
        }
        vec![ModelStep::Call {
            tool: "none".into(),
            kind: Kind::Read,
            subject: "a".into(),
            args: String::new(),
        }]
    }
}

/// The notes of one prompt run after `switches`.
fn noted(switches: &[Mode]) -> Vec<(u64, String)> {
    let (mut engine, _) = Engine::new();
    let (mut model, mut policy) = (Reader::default(), MockPolicy::default());
    let tools = MockTools { tools: Vec::new() };
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    for mode in switches {
        driver.push(Event::Mode(*mode));
    }
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 1_000);
    assert_eq!(model.requests, 3);
    model.noted
}

#[test]
fn a_switch_is_said_once_and_the_way_back_not_at_all() {
    let said = noted(&[Mode::Confirm]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, 1);
    assert!(
        said[0].1.starts_with("the operator switched to confirm: "),
        "{said:?}"
    );
    assert!(noted(&[Mode::Confirm, Mode::Auto]).is_empty());
    assert!(noted(&[]).is_empty());
}
