//! The operator queue (#546), seen through the engine. The traces are the
//! counterexamples of `spec/HarnessAsk.tla`'s mutants: an answer that goes
//! to whatever is in front (`AnswerByPlace`), a new request that takes the
//! front (`Preempt`), a request kept after its agent ended (`KeepOnStop`),
//! a request shown again after a resume (`ReopenOnResume`) and a session
//! approval that survives one (`KeepOnResume`).
use super::batch::{started, waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Closure, Command, Event, Released, View};
use crate::id::{AgentId, CallId, RequestId};
use crate::replay;
use crate::site::{Site, Verdict};
use crate::tool::Kind;
use crate::turn::Phase;
use writfold_core::guard::Decision;

const MAIN: AgentId = AgentId::MAIN;

/// A site that itself says `ask`: something is owed and was refused twice.
pub(super) fn asking() -> Verdict {
    Verdict {
        decision: Decision::Ask,
        ..Verdict::pass()
    }
}

/// The call asks for no sandbox: the reach a session approval is held for.
fn outside(mut wanted: crate::event::Wanted) -> crate::event::Wanted {
    wanted.args = r#"{"outside":true,"why":"test"}"#.into();
    wanted
}

pub(super) fn asked_shell(engine: &mut Engine, commands: &[&str]) -> Vec<Command> {
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: commands
            .iter()
            .map(|text| outside(want("shell", Kind::Shell, text)))
            .collect(),
    });
    let judged = waits(&all);
    let mut out = Vec::new();
    for (agent, site, consult, call) in judged {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    out
}

/// The operator's answer, naming the call the box showed: the digest of the
/// request's call when it is open (an answer for none names none).
pub(super) fn answer(engine: &Engine, request: u64, answer: Answer) -> Event {
    let digest = (engine.asks.iter())
        .find(|open| open.request == RequestId(request))
        .map(|open| engine.digest.of(&open.call))
        .unwrap_or_default();
    Event::OperatorAnswer {
        request: RequestId(request),
        answer,
        words: 2,
        said: None,
        digest,
    }
}

fn shown(commands: &[Command]) -> Vec<(RequestId, u64)> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Ask { request, call, .. } => Some((*request, call.id.0)),
            _ => None,
        })
        .collect()
}

fn dispatched(commands: &[Command]) -> Vec<CallId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        })
        .collect()
}

fn closed(commands: &[Command]) -> Vec<(RequestId, Closure)> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(View::Closed { request, how }) => Some((*request, *how)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_call_that_asks_raises_one_request_and_shows_it() {
    let mut engine = started();
    let out = asked_shell(&mut engine, &["git push origin main"]);
    assert_eq!(shown(&out), [(RequestId(1), 1)]);
    assert_eq!(engine.waiting(), [RequestId(1)]);
    assert!(dispatched(&out).is_empty(), "nothing runs before an answer");
    assert_eq!(
        engine.phase(MAIN),
        Some(Phase::Asking(CallId(1), asking_wait(&engine)))
    );
}

fn asking_wait(engine: &Engine) -> crate::id::Consult {
    match engine.phase(MAIN) {
        Some(Phase::Asking(_, wait)) => wait,
        _ => crate::id::Consult(0),
    }
}

#[test]
fn an_approval_dispatches_the_call_once_and_a_second_answer_changes_nothing() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    let first = engine.step(answer(&engine, 1, Answer::Once));
    assert_eq!(dispatched(&first), [CallId(1)]);
    assert_eq!(closed(&first), [(RequestId(1), Closure::Answered)]);
    let again = engine.step(answer(&engine, 1, Answer::Once));
    assert!(again.is_empty(), "a double answer did something: {again:?}");
}

/// Why a call needed an answer is not its result: once allowed, the model
/// is given what it returned, and its block closes.
#[test]
fn an_approved_calls_result_is_what_the_model_is_given() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    engine.step(answer(&engine, 1, Answer::Once));
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("pushed"),
    });
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    let given: Vec<&Released> = (out.iter())
        .filter_map(|command| match command {
            Command::Request { released, .. } => Some(released),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        matches!(given[..], [Released::Result { call: CallId(1), outcome }] if outcome.text == "pushed"),
        "{given:?}"
    );
    assert!(out.iter().any(|command| matches!(
        command,
        Command::Show(View::CallFinished {
            call: CallId(1),
            ..
        })
    )));
}

/// Judge everything `out` consults on as passing; what follows is added.
pub(super) fn pass_all(engine: &mut Engine, out: &mut Vec<Command>) {
    for (agent, site, consult, call) in waits(out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
}

/// A call that waits for the operator is not shown as refused, and one a
/// session approval covers is given its result too.
#[test]
fn a_covered_calls_result_is_given_and_a_waiting_call_is_not_refused() {
    let refused =
        |out: &[Command]| (out.iter()).any(|c| matches!(c, Command::Show(View::Refused { .. })));
    let mut engine = started();
    let asked = asked_shell(&mut engine, &["git push origin main"]);
    assert!(!refused(&asked), "{asked:?}");
    engine.step(answer(&engine, 1, Answer::Session));
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("pushed"),
    });
    pass_all(&mut engine, &mut out);
    let covered = asked_shell(&mut engine, &["git push origin main"]);
    assert_eq!(shown(&covered), [], "the session approval covers it");
    assert_eq!(dispatched(&covered), [CallId(2)]);
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(2),
        outcome: super::batch::ok("pushed again"),
    });
    pass_all(&mut engine, &mut out);
    assert!(!refused(&covered) && !refused(&out));
    assert!(out.iter().any(|command| matches!(
        command,
        Command::Request { released, .. }
            if matches!(released[..], [Released::Result { call: CallId(2), .. }])
    )));
}

#[test]
fn a_refusal_gives_the_model_a_refusal_and_runs_nothing() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    let out = engine.step(answer(&engine, 1, Answer::Refuse));
    assert!(dispatched(&out).is_empty());
    let refused = out.iter().any(|command| {
        matches!(command, Command::Request { released, .. }
            if released.iter().any(|r| matches!(r, Released::Refusal { call, .. } if *call == CallId(1))))
    });
    assert!(refused, "the model was not told: {out:?}");
}

#[test]
fn an_answer_for_a_request_that_is_not_in_front_takes_nothing() {
    // AnswerByPlace: the answer for the second goes to the first.
    let mut engine = started();
    let out = asked_shell(
        &mut engine,
        &["git push origin main", "npm publish --access public"],
    );
    assert_eq!(shown(&out), [(RequestId(1), 1)], "only the front is shown");
    assert_eq!(engine.waiting(), [RequestId(1), RequestId(2)]);
    let early = engine.step(answer(&engine, 2, Answer::Once));
    assert!(early.is_empty(), "it took the front: {early:?}");
    assert_eq!(engine.waiting(), [RequestId(1), RequestId(2)]);
    let first = engine.step(answer(&engine, 1, Answer::Once));
    assert_eq!(dispatched(&first), [CallId(1)]);
    assert_eq!(shown(&first), [(RequestId(2), 2)], "the next is shown now");
    let second = engine.step(answer(&engine, 2, Answer::Refuse));
    assert!(dispatched(&second).is_empty());
    assert!(engine.waiting().is_empty());
}

#[test]
fn a_request_raised_later_never_takes_the_front() {
    // Preempt: the second raise went to the front.
    let mut engine = started();
    let out = asked_shell(
        &mut engine,
        &["git push origin main", "npm publish --access public"],
    );
    assert_eq!(shown(&out).len(), 1, "one box at a time: {out:?}");
    assert_eq!(engine.waiting().first(), Some(&RequestId(1)));
}

#[test]
fn an_agents_end_withdraws_its_request_and_a_late_answer_does_nothing() {
    // KeepOnStop, and the late answer of the model.
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    let out = engine.step(Event::Interrupt { agent: MAIN });
    assert_eq!(closed(&out), [(RequestId(1), Closure::Withdrawn)]);
    assert!(engine.waiting().is_empty());
    let late = engine.step(answer(&engine, 1, Answer::Once));
    assert!(late.is_empty(), "a late answer did something: {late:?}");
}

#[test]
fn a_session_answer_covers_a_later_command_with_the_same_first_words() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    engine.step(answer(&engine, 1, Answer::Session));
    assert_eq!(engine.approvals().len(), 1);
    assert_eq!(engine.approvals()[0].1, "git push");
    // Finish the first call so the next step can begin.
    let back = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("pushed"),
    });
    for (agent, site, consult, call) in waits(&back) {
        engine.step(super::children::pass(agent, site, consult, call));
    }
    let mut again = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![outside(want("shell", Kind::Shell, "git push origin dev"))],
    });
    let judged = waits(&again);
    again.clear();
    for (agent, site, consult, call) in judged {
        again.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    assert!(shown(&again).is_empty(), "it asked again: {again:?}");
    assert_eq!(dispatched(&again).len(), 1);
}

#[test]
fn a_session_answer_never_covers_a_command_that_is_not_one_plain_argv() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main; rm -rf x"]);
    engine.step(answer(&engine, 1, Answer::Session));
    assert!(engine.approvals().is_empty(), "{:?}", engine.approvals());
}

#[test]
fn a_revoked_approval_covers_nothing() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    engine.step(answer(&engine, 1, Answer::Session));
    let id = engine.approvals()[0].0;
    engine.step(Event::Revoke { approval: id });
    assert!(engine.approvals().is_empty());
}

#[test]
fn a_resume_closes_the_open_request_and_holds_no_approval() {
    // ReopenOnResume and KeepOnResume.
    let mut engine = started();
    asked_shell(
        &mut engine,
        &["git push origin main", "npm publish --access public"],
    );
    engine.step(answer(&engine, 1, Answer::Session));
    assert_eq!(engine.approvals().len(), 1);
    let mut out = Vec::new();
    for event in replay::close(&engine) {
        out.extend(engine.step(event));
    }
    assert_eq!(closed(&out)[0], (RequestId(2), Closure::Resumed));
    assert!(engine.waiting().is_empty());
    assert!(engine.approvals().is_empty());
    assert!(shown(&out).is_empty(), "a request was shown again: {out:?}");
    assert_eq!(engine.phase(MAIN), Some(Phase::Idle));
}

#[test]
fn a_replayed_journal_with_an_open_request_shows_nothing_new_after_close() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    let events = vec![Event::Prompt {
        agent: MAIN,
        text: "go".into(),
    }];
    let (mut fresh, _) = replay::replay(events);
    let out: Vec<Command> = replay::close(&fresh)
        .into_iter()
        .flat_map(|event| fresh.step(event))
        .collect();
    assert!(shown(&out).is_empty());
}

#[test]
fn a_wait_ends_at_its_deadline_when_one_is_set() {
    let (engine, _) = Engine::new();
    let mut engine = engine.with_ask_wait(Some(5_000));
    let opening = super::prompted(&mut engine);
    engine.step(super::children::pass(
        MAIN,
        Site::PromptSubmit,
        super::must(opening, "the prompt was not judged"),
        None,
    ));
    asked_shell(&mut engine, &["git push origin main"]);
    let early = engine.step(Event::Tick { now_ms: 4_999 });
    assert!(closed(&early).is_empty());
    let late = engine.step(Event::Tick { now_ms: 5_000 });
    assert_eq!(closed(&late), [(RequestId(1), Closure::Expired)]);
    assert!(dispatched(&late).is_empty());
}

#[test]
fn with_no_operator_a_call_that_asks_is_refused_and_no_request_is_raised() {
    let (engine, _) = Engine::new();
    let mut engine = engine.without_operator();
    let opening = super::prompted(&mut engine);
    engine.step(super::children::pass(
        MAIN,
        Site::PromptSubmit,
        super::must(opening, "the prompt was not judged"),
        None,
    ));
    let out = asked_shell(&mut engine, &["git push origin main"]);
    assert!(shown(&out).is_empty());
    assert!(engine.waiting().is_empty());
    let said = out.iter().any(|command| {
        matches!(command, Command::Show(View::Refused { fix: Some(fix), .. })
            if fix == "none without an operator")
    });
    assert!(said, "no refusal said why: {out:?}");
}

#[test]
fn only_the_asking_call_waits_and_the_others_of_its_step_run() {
    let mut engine = started();
    let mut out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![
            want("read", Kind::Read, "a.rs"),
            want("shell", Kind::Shell, "git push origin main"),
        ],
    });
    let judged = waits(&out);
    out.clear();
    for (agent, site, consult, call) in judged {
        let verdict = if call == Some(CallId(2)) {
            asking()
        } else {
            Verdict::pass()
        };
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict,
        }));
    }
    assert_eq!(dispatched(&out), [CallId(1)], "the read runs: {out:?}");
    assert_eq!(shown(&out), [(RequestId(2 - 1), 2)]);
}

/// An approval names the call the box showed: an answer carrying the
/// digest of other bytes takes nothing, and the right digest does.
#[test]
fn an_answer_for_other_bytes_changes_nothing() {
    let mut engine = started();
    asked_shell(&mut engine, &["gh pr create"]);
    let mut wrong = answer(&engine, 1, Answer::Once);
    if let Event::OperatorAnswer { digest, .. } = &mut wrong {
        *digest = "sha256:other".into();
    }
    assert!(engine.step(wrong).is_empty(), "an answer for other bytes");
    assert_eq!(engine.waiting(), vec![RequestId(1)]);
    let right = engine.step(answer(&engine, 1, Answer::Once));
    assert!(!right.is_empty());
    assert!(engine.waiting().is_empty());
}
