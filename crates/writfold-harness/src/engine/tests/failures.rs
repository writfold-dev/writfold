//! The failures `spec/HarnessSite.tla` models (#465), one engine test
//! each: a policy worker that never answers, a result that cannot be
//! recorded, a verdict repeated or late, and a tool result after an
//! interrupt.
use super::{answer, asked, must, prompted};
use crate::engine::Engine;
use crate::event::{Command, Event, Released, View};
use crate::id::{AgentId, CallId, Consult};
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::{Ended, Phase};

/// Long after every site's deadline.
const LATER: u64 = 1_000_000;

fn ended(commands: &[Command]) -> Option<Ended> {
    commands.iter().find_map(|command| match command {
        Command::Show(View::TurnEnded { how, .. }) => Some(*how),
        _ => None,
    })
}

fn dispatches(commands: &[Command]) -> usize {
    (commands.iter())
        .filter(|command| matches!(command, Command::Dispatch { .. }))
        .count()
}

fn released_results(commands: &[Command]) -> usize {
    (commands.iter())
        .map(|command| match command {
            Command::Request { released, .. } => (released.iter())
                .filter(|row| matches!(row, Released::Result { .. }))
                .count(),
            _ => 0,
        })
        .sum()
}

fn requests(commands: &[Command]) -> usize {
    (commands.iter())
        .filter(|command| matches!(command, Command::Request { .. }))
        .count()
}

fn outcome() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "ok".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

/// A prompt passed and a call at the pre-tool site: the wait and the call.
fn judging(engine: &mut Engine) -> (Consult, CallId) {
    let opening = must(prompted(engine), "the prompt was not judged");
    engine.step(answer(Site::PromptSubmit, opening, Verdict::pass()));
    let asked = engine.step(Event::ModelCall {
        agent: AgentId::MAIN,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "cargo test".into(),
        args: String::new(),
    });
    let found = asked.iter().find_map(|command| match command {
        Command::Consult {
            consult,
            call: Some(call),
            ..
        } => Some((Consult(consult.0), call.id)),
        _ => None,
    });
    assert!(found.is_some(), "the call was not judged: {asked:?}");
    found.unwrap_or((Consult(0), CallId(0)))
}

fn pre_tool(consult: Consult, call: CallId, verdict: Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::PreTool,
        consult,
        call: Some(call),
        verdict,
    }
}

/// A call dispatched and returned: the post-tool wait.
fn settling(engine: &mut Engine) -> (Consult, CallId) {
    let (wait, call) = judging(engine);
    assert_eq!(
        dispatches(&engine.step(pre_tool(wait, call, Verdict::pass()))),
        1
    );
    let returned = engine.step(Event::ToolReturned {
        call,
        outcome: outcome(),
    });
    assert_eq!(
        requests(&returned),
        0,
        "released before its record: {returned:?}"
    );
    (
        must(asked(&returned), "the post-tool site was not asked"),
        call,
    )
}

fn post_tool(consult: Consult, call: CallId, verdict: Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::PostTool,
        consult,
        call: Some(call),
        verdict,
    }
}

/// A policy worker that never answers the prompt-submit site: the prompt
/// is declined, never passed.
#[test]
fn a_silent_policy_declines_the_prompt_at_its_deadline() {
    let (mut engine, _) = Engine::new();
    must(prompted(&mut engine), "the prompt was not judged");
    let late = engine.step(Event::Tick { now_ms: LATER });
    assert_eq!(ended(&late), Some(Ended::Declined));
    assert_eq!(requests(&late), 0);
}

/// A stop site that never answers counts as a refusal: the turn goes on,
/// it does not settle.
#[test]
fn a_silent_stop_site_continues_the_turn() {
    let (mut engine, _) = Engine::new();
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(Site::PromptSubmit, opening, Verdict::pass()));
    must(
        asked(&engine.step(Event::ModelDone {
            agent: AgentId::MAIN,
        })),
        "the stop was not judged",
    );
    let late = engine.step(Event::Tick { now_ms: LATER });
    assert_ne!(ended(&late), Some(Ended::Settled));
    assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Model));
}

/// A result is released only after the post-tool site recorded it, and
/// carries that record.
#[test]
fn a_result_is_released_only_with_its_record() {
    let (mut engine, _) = Engine::new();
    let (wait, call) = settling(&mut engine);
    let mut recorded = Verdict::pass();
    recorded.record = Some("ledger:run cargo test".into());
    let released = engine.step(post_tool(wait, call, recorded));
    let records: Vec<Option<String>> = (released.iter())
        .flat_map(|command| match command {
            Command::Request { released, .. } => released.clone(),
            _ => Vec::new(),
        })
        .filter_map(|row| match row {
            Released::Result { outcome, .. } => Some(outcome.receipt.record),
            _ => None,
        })
        .collect();
    assert_eq!(records, [Some("ledger:run cargo test".to_owned())]);
}

/// A record the post-tool site refused to write withholds the result.
#[test]
fn a_refused_record_withholds_the_result() {
    let (mut engine, _) = Engine::new();
    let (wait, call) = settling(&mut engine);
    let refused = Verdict::deny("the ledger could not be written", "free the disk");
    let held = engine.step(post_tool(wait, call, refused));
    assert_eq!(ended(&held), Some(Ended::Held));
    assert_eq!(released_results(&held), 0);
}

/// A post-tool site that never answers withholds the result.
#[test]
fn a_silent_post_tool_site_withholds_the_result() {
    let (mut engine, _) = Engine::new();
    settling(&mut engine);
    let held = engine.step(Event::Tick { now_ms: LATER });
    assert_eq!(ended(&held), Some(Ended::Held));
    assert_eq!(released_results(&held), 0);
}

/// The same pass delivered twice dispatches the call once.
#[test]
fn a_repeated_pass_dispatches_once() {
    let (mut engine, _) = Engine::new();
    let (wait, call) = judging(&mut engine);
    assert_eq!(
        dispatches(&engine.step(pre_tool(wait, call, Verdict::pass()))),
        1
    );
    assert_eq!(
        dispatches(&engine.step(pre_tool(wait, call, Verdict::pass()))),
        0
    );
}

/// A pass that arrives after its site's deadline refused the call
/// dispatches nothing.
#[test]
fn a_pass_after_the_deadline_dispatches_nothing() {
    let (mut engine, _) = Engine::new();
    let (wait, call) = judging(&mut engine);
    engine.step(Event::Tick { now_ms: LATER });
    assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Model));
    assert_eq!(
        dispatches(&engine.step(pre_tool(wait, call, Verdict::pass()))),
        0
    );
}

/// A tool result that arrives after an interrupt is kept as history and
/// never released, then or in the next turn.
#[test]
fn a_late_result_after_an_interrupt_is_never_released() {
    let (mut engine, _) = Engine::new();
    let (wait, call) = judging(&mut engine);
    engine.step(pre_tool(wait, call, Verdict::pass()));
    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    let late = engine.step(Event::ToolReturned {
        call,
        outcome: outcome(),
    });
    assert!(
        late.iter()
            .all(|command| matches!(command, Command::Show(View::Notice { .. }))),
        "{late:?}"
    );
    let opening = must(prompted(&mut engine), "the next prompt was not judged");
    let next = engine.step(answer(Site::PromptSubmit, opening, Verdict::pass()));
    assert_eq!(requests(&next), 1);
    assert_eq!(released_results(&next), 0);
}
