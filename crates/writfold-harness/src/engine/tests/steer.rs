//! What the operator types during a turn (#872): one test for each property
//! of `spec/HarnessSteer.tla`.
use super::*;
use crate::{
    event::Released,
    id::Consult,
    site::{Injection, Site, Verdict},
    tool::{Coverage, Outcome, Receipt},
};

fn prompt(text: &str) -> Event {
    Event::Prompt {
        agent: AgentId::MAIN,
        text: text.to_owned(),
        blocks: Vec::new(),
    }
}

fn verdict(site: Site, consult: Consult, call: Option<CallId>, verdict: Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site,
        consult,
        call,
        verdict,
    }
}

/// Answer every site with a pass until none is asked: all commands seen.
fn passed(engine: &mut Engine, first: Vec<Command>) -> Vec<Command> {
    let mut all = Vec::new();
    let mut todo = first;
    while !todo.is_empty() {
        let mut next = Vec::new();
        for command in &todo {
            if let Command::Consult {
                site,
                consult,
                call,
                ..
            } = command
            {
                let call = call.as_ref().map(|call| call.id);
                next.extend(engine.step(verdict(*site, *consult, call, Verdict::pass())));
            }
        }
        all.append(&mut todo);
        todo = next;
    }
    all
}

/// What each request in `commands` holds, in short.
fn requests(commands: &[Command]) -> Vec<Vec<String>> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Request { released, .. } => Some(
                (released.iter())
                    .map(|one| match one {
                        Released::Prompt { text, .. } => format!("prompt {text}"),
                        Released::Result { .. } => "result".to_owned(),
                        Released::Note { text, .. } => format!("note {text}"),
                        other => format!("{other:?}"),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

fn given_back(commands: &[Command]) -> Vec<&str> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(View::GivenBack { text, .. }) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// A turn whose model asked for one read, which now runs.
fn in_a_call() -> (Engine, CallId) {
    let (mut engine, _) = Engine::new();
    let first = engine.step(prompt("one"));
    assert_eq!(requests(&passed(&mut engine, first)), [["prompt one"]]);
    let asked = engine.step(Event::ModelCall {
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "a.rs".into(),
        args: String::new(),
    });
    let all = passed(&mut engine, asked);
    let call = (all.iter())
        .find_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        })
        .unwrap_or(CallId(0));
    (engine, call)
}

fn returned(call: CallId) -> Event {
    Event::ToolReturned {
        call,
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: "x".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        },
    }
}

#[test]
fn a_message_goes_with_the_next_request_after_the_result_and_in_order() {
    let (mut engine, call) = in_a_call();
    for text in ["two", "three"] {
        let out = engine.step(prompt(text));
        assert!(
            requests(&out).is_empty(),
            "never between a call and its result"
        );
    }
    let out = engine.step(returned(call));
    let out = passed(&mut engine, out);
    assert_eq!(requests(&out), [["result", "prompt two", "prompt three"]]);
    // Once, and as prompts of the transcript.
    let again = engine.step(Event::ModelDone {
        agent: AgentId::MAIN,
    });
    let again = passed(&mut engine, again);
    assert!(requests(&again).is_empty() && given_back(&again).is_empty());
    let prompts: Vec<_> = engine.agents[&AgentId::MAIN]
        .prompts
        .iter()
        .map(|(text, passed)| (text.as_str(), *passed))
        .collect();
    assert_eq!(prompts, [("one", true), ("two", true), ("three", true)]);
}

#[test]
fn a_turn_that_ends_first_starts_the_next_one_with_what_waits() {
    let (mut engine, _) = Engine::new();
    let first = engine.step(prompt("one"));
    passed(&mut engine, first);
    engine.step(prompt("two"));
    engine.step(prompt("three"));
    let done = engine.step(Event::ModelDone {
        agent: AgentId::MAIN,
    });
    let out = passed(&mut engine, done);
    assert_eq!(requests(&out), [["prompt two", "prompt three"]]);
}

#[test]
fn a_stop_and_up_give_everything_back_and_start_nothing() {
    for event in [
        Event::Interrupt {
            agent: AgentId::MAIN,
        },
        Event::TakeBack,
        Event::ModelFailed {
            agent: AgentId::MAIN,
            reason: "no".into(),
        },
    ] {
        let (mut engine, _) = Engine::new();
        let first = engine.step(prompt("one"));
        passed(&mut engine, first);
        engine.step(prompt("two"));
        engine.step(prompt("three"));
        let out = engine.step(event);
        assert_eq!(given_back(&out), ["two\n\nthree"]);
        let out = passed(&mut engine, out);
        assert!(requests(&out).is_empty());
        assert!(engine.waiting.is_empty());
    }
}

#[test]
fn a_stop_while_the_prompt_site_looks_gives_them_back_too() {
    let (mut engine, call) = in_a_call();
    engine.step(prompt("two"));
    // The result is judged; the site for the message has not answered.
    let out = engine.step(returned(call));
    let settled: Vec<Event> = (out.iter())
        .filter_map(|command| match command {
            Command::Consult {
                site: Site::PostTool,
                consult,
                call,
                ..
            } => {
                let call = call.as_ref().map(|call| call.id);
                Some(verdict(Site::PostTool, *consult, call, Verdict::pass()))
            }
            _ => None,
        })
        .collect();
    for event in settled {
        let out = engine.step(event);
        assert!(requests(&out).is_empty(), "held for prompt-submit");
    }
    let out = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert_eq!(given_back(&out), ["two"]);
}

#[test]
fn a_rule_judges_each_message_and_a_refused_one_goes_back() {
    let (mut engine, call) = in_a_call();
    engine.step(prompt("bad"));
    engine.step(prompt("good"));
    let mut todo = engine.step(returned(call));
    let mut all = Vec::new();
    while !todo.is_empty() {
        let mut next = Vec::new();
        for command in &todo {
            if let Command::Consult {
                site,
                consult,
                call,
                said,
                ..
            } = command
            {
                let mut answer = Verdict::pass();
                if said.as_deref() == Some("bad") {
                    answer = Verdict::deny("not that", "say it another way");
                } else if said.as_deref() == Some("good") {
                    answer.injected.push(Injection {
                        source: "rule".into(),
                        text: "mind this".into(),
                        required: false,
                    });
                }
                let call = call.as_ref().map(|call| call.id);
                next.extend(engine.step(verdict(*site, *consult, call, answer)));
            }
        }
        all.append(&mut todo);
        todo = next;
    }
    assert_eq!(
        requests(&all),
        [["result", "prompt good", "note mind this"]]
    );
    assert_eq!(given_back(&all), ["bad"]);
    assert!((all.iter()).any(|command| matches!(
        command,
        Command::Show(View::Refused { site: Site::PromptSubmit, reason, .. }) if reason == "not that"
    )));
}

#[test]
fn one_over_the_limit_goes_back_at_once() {
    let (mut engine, _) = Engine::new();
    let first = engine.step(prompt("one"));
    passed(&mut engine, first);
    for _ in 0..crate::engine::steer::LIMIT {
        assert!(given_back(&engine.step(prompt("m"))).is_empty());
    }
    assert_eq!(given_back(&engine.step(prompt("over"))), ["over"]);
}

/// A crash with messages waiting, in a turn or in a cut asked for between
/// turns: the resume gives them back and sends nothing.
#[test]
fn a_resume_gives_back_what_waited() {
    let cut = || Event::Compact { asked: None };
    for first in [prompt("one"), cut()] {
        let (mut engine, _) =
            crate::replay::replay([first.clone(), prompt("two"), prompt("three")]);
        let held: Vec<&str> = engine.waiting.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(held, ["two", "three"], "after {first:?}");
        let mut out = Vec::new();
        for event in crate::replay::close(&engine) {
            out.extend(engine.step(event));
        }
        assert_eq!(given_back(&out), ["two\n\nthree"], "after {first:?}");
        assert!(requests(&out).is_empty(), "nothing runs until it is sent");
        assert!(engine.waiting.is_empty());
    }
}
