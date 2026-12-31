//! A turn's allowance of model requests (#1581): said before its end, its
//! end said, and no child started that would be cut.
use super::*;
use crate::{
    event::{Released, Setup},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply},
    port::{Model, ModelStep},
    tool::Coverage,
};

/// A model that reads until its `answer`th request, asking the children of
/// `spawns` in the response to the request of that number.
#[derive(Default)]
struct Caller {
    requests: u64,
    answer: Option<u64>,
    spawns: Option<(u64, u64)>,
    /// The number of each request that carried the note, and the note.
    noted: Vec<(u64, String)>,
    /// What each call's result said.
    results: Vec<String>,
}

fn call(tool: &str, kind: Kind, subject: &str, args: String) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args,
    }
}

impl Model for Caller {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        if agent != AgentId::MAIN {
            return vec![ModelStep::Text("read".into()), ModelStep::Done];
        }
        self.requests += 1;
        for one in released {
            match one {
                Released::Note { source, text } if source == "requests" => {
                    self.noted.push((self.requests, text.clone()));
                }
                Released::Result { outcome, .. } => self.results.push(outcome.text.clone()),
                _ => {}
            }
        }
        match self.spawns {
            Some((at, asked)) if at == self.requests => {
                let args = format!(r#"{{"task":"look","requests":{asked}}}"#);
                vec![call("spawn", Kind::Spawn, "one", args)]
            }
            _ if Some(self.requests) == self.answer => {
                vec![ModelStep::Text("done".into()), ModelStep::Done]
            }
            _ => vec![call("read", Kind::Read, "a", String::new())],
        }
    }
}

fn reads() -> MockTools {
    let reply = Reply {
        subject: "",
        progress: &[],
        text: "ok",
        source: "a",
        coverage: Coverage::Whole,
    };
    MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![reply],
        }],
    }
}

/// One prompt run to its end.
fn turn(requests: Option<u64>, mut model: Caller) -> (Vec<View>, Caller, Engine) {
    let (mut engine, _) = Engine::new();
    let (mut policy, tools) = (MockPolicy::default(), reads());
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    driver.push(Event::Configure(Box::new(Setup {
        standings: Default::default(),
        own_trees: false,
        former_addresses: false,
        no_operator: false,
        requests,
        compact: None,
    })));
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
    let shown = driver.settle(&mut engine, &mut ports, 100_000);
    assert!(driver.idle());
    (shown, model, engine)
}

/// The end of the main turn, and what stood before it of an allowance.
fn end(shown: &[View]) -> (Option<u64>, Option<Ended>) {
    let said = shown.iter().find_map(|view| match view {
        View::OutOfRequests(allowance) => Some(*allowance),
        _ => None,
    });
    let ended = shown.iter().rev().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    });
    (said, ended)
}

#[test]
fn the_request_that_leaves_few_carries_the_note_and_the_end_is_said() {
    for (set, allowance, left) in [(None, 300, 10), (Some(30), 30, 6), (Some(50), 50, 10)] {
        let (shown, model, _) = turn(set, Caller::default());
        assert_eq!(model.requests, allowance);
        let note = format!(
            "{left} model requests left in this turn: bring the work to a state you can report, and say what is left"
        );
        assert_eq!(model.noted, [(allowance - left, note)]);
        assert_eq!(end(&shown), (Some(allowance), Some(Ended::Interrupted)));
    }
}

/// An answer that takes the last request is an answer; a turn that stays
/// away from the mark has no note.
#[test]
fn an_answer_on_the_last_request_is_said_to_be_the_last() {
    let answer = |at| Caller {
        answer: Some(at),
        ..Caller::default()
    };
    let (shown, ..) = turn(Some(30), answer(30));
    assert_eq!(end(&shown), (None, Some(Ended::Settled)));
    let (shown, model, _) = turn(Some(30), answer(23));
    assert_eq!(end(&shown), (None, Some(Ended::Settled)));
    assert!(model.noted.is_empty());
}

#[test]
fn a_child_that_would_be_cut_is_not_started() {
    // The fifth request of 30 asks for 40, then the 26th for as many.
    let spawns = |at, asked| Caller {
        spawns: Some((at, asked)),
        answer: Some(at + 1),
        ..Caller::default()
    };
    let started = |shown: &[View]| {
        (shown.iter()).any(|view| {
            matches!(
                view,
                View::AgentAdded {
                    parent: Some(_),
                    ..
                }
            )
        })
    };
    let (shown, model, _) = turn(Some(30), spawns(26, 40));
    assert!(!started(&shown));
    let said = model.results.last().cloned().unwrap_or_default();
    assert!(
        said.contains(
            "40 model requests were asked and 3 can be granted, with 4 left in this turn"
        ),
        "{said}"
    );
    let (shown, ..) = turn(None, spawns(40, 40));
    assert!(started(&shown));
}

/// Children also receive a one-shot low-budget note before their requests run
/// out: `low(granted).max(1)` for `granted > 1`, and none for `granted == 1`
/// (#1910).
#[test]
fn children_are_warned_once_before_their_request_budget_runs_out() {
    struct ChildCaller {
        asked: u64,
        main_requests: u64,
        child_requests: u64,
        child_noted: Vec<(u64, String)>,
    }

    impl Model for ChildCaller {
        fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
            if agent == AgentId::MAIN {
                self.main_requests += 1;
                if self.main_requests == 1 {
                    let args = format!(r#"{{"task":"look","requests":{}}}"#, self.asked);
                    return vec![call("spawn", Kind::Spawn, "worker", args)];
                }
                return vec![ModelStep::Text("done".into()), ModelStep::Done];
            }
            self.child_requests += 1;
            for one in released {
                if let Released::Note { source, text } = one
                    && source == "requests"
                {
                    self.child_noted.push((self.child_requests, text.clone()));
                }
            }
            if self.child_requests >= self.asked {
                vec![ModelStep::Text("summary".into()), ModelStep::Done]
            } else {
                vec![call("read", Kind::Read, "a", String::new())]
            }
        }
    }

    for (asked, expected_left) in [(1, None), (3, Some(1)), (6, Some(1)), (14, Some(2))] {
        let (mut engine, _) = Engine::new();
        let (mut policy, tools) = (MockPolicy::default(), reads());
        let mut journal = MemoryJournal::default();
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
            blocks: Vec::new(),
        });
        let mut model = ChildCaller {
            asked,
            main_requests: 0,
            child_requests: 0,
            child_noted: Vec::new(),
        };
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        let _ = driver.settle(&mut engine, &mut ports, 100_000);
        assert!(driver.idle());
        assert_eq!(model.child_requests, asked, "asked={asked}");
        match expected_left {
            None => assert!(model.child_noted.is_empty(), "asked={asked}"),
            Some(left) => {
                let unit = if left == 1 {
                    "model request"
                } else {
                    "model requests"
                };
                let want = format!(
                    "{left} {unit} left in this turn: bring the work to a state you can report, and say what is left"
                );
                assert_eq!(
                    model.child_noted,
                    vec![(asked - left, want)],
                    "asked={asked}"
                );
            }
        }
    }
}
