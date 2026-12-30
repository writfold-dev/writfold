//! Exact-command session answers for runs past the sandbox (#1351).
use super::{MAIN, asked, dispatched, judged, run, with};
use crate::engine::Engine;
use crate::engine::tests::{ask, batch, children, lent};
use crate::event::{Answer, Command, Event};
use crate::id::CallId;
use crate::site::Verdict;
use writfold_core::native::approval::Standing;

const OUTSIDE: &str = r#"{"outside":true}"#;

/// An engine with a session yes to `make check` outside, which ran.
fn said_yes() -> Engine {
    let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
    judged(&mut engine, run("make check", OUTSIDE));
    engine.step(ask::answer(&engine, 1, Answer::Session));
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: batch::ok("done"),
    });
    ask::pass_all(&mut engine, &mut out);
    engine
}

/// The yes passes the very run with no box, and what the call holds says
/// which approval did (#1351).
#[test]
fn a_run_passed_by_an_earlier_yes_names_the_approval() {
    let mut engine = said_yes();
    let id = engine.approvals()[0].0;
    let (_, out) = judged(&mut engine, run("make check", OUTSIDE));
    let call = out.iter().find_map(|command| match command {
        Command::Dispatch { permit } => Some(permit.call().clone()),
        _ => None,
    });
    let named = call.and_then(|call| match engine.at_start(&call) {
        crate::engine::AtStart::Start(allowed) => allowed.answered_by(),
        _ => None,
    });
    assert_eq!(named, Some(id), "{out:?}");
}

#[test]
fn a_session_yes_to_a_run_ends_with_a_resume_or_a_revoke() {
    for revoke in [false, true] {
        let mut engine = said_yes();
        let approval = engine.approvals()[0].0;
        engine.step(match revoke {
            true => Event::Revoke { approval },
            false => Event::Resumed,
        });
        assert!(engine.approvals().is_empty());
        let (_, out) = judged(&mut engine, run("make check", OUTSIDE));
        assert!(asked(&out) && !dispatched(&out), "{revoke}: {out:?}");
    }
}

#[test]
fn a_session_yes_to_a_run_does_not_answer_a_rule_that_asks() {
    let mut engine = said_yes();
    let mut out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![run("make check", OUTSIDE)],
    });
    let mut rule = Verdict::deny("a rule asks", "");
    rule.decision = writfold_core::guard::Decision::Ask.into();
    rule.fix = None;
    for (agent, site, consult, call) in batch::waits(&out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: rule.clone(),
        }));
    }
    assert!(asked(&out) && !dispatched(&out), "{out:?}");
}

/// The same line with another network flag from the host is another run.
#[test]
fn a_session_yes_to_a_run_is_for_its_network_too() {
    let mut engine = said_yes();
    let mut call = run("make check", OUTSIDE);
    call.net = true;
    let (_, out) = judged(&mut engine, call);
    assert!(asked(&out) && !dispatched(&out), "{out:?}");
}

/// A child's equal words are another run, though it may run outside: its
/// folder is its own.
#[test]
fn a_session_yes_to_a_run_is_not_a_childs() {
    let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
    let child = children::spawned(&mut engine, MAIN, CallId(1));
    lent::returned(&mut engine, CallId(1));
    // It holds every right its parent does, the shared tree's write too.
    let all = crate::profile::all_acts();
    if let Some(state) = engine.agents.get_mut(&child) {
        state.lacks.clear();
        state.askable = all;
    }
    let (_, out) = judged(&mut engine, run("make check", OUTSIDE));
    assert!(asked(&out), "{out:?}");
    engine.step(ask::answer(&engine, 1, Answer::Session));
    assert_eq!(engine.approvals().len(), 1);
    engine.writer = Some(child);
    let out = lent::judged(&mut engine, child, run("make check", OUTSIDE));
    assert!(asked(&out) && !dispatched(&out), "{out:?}");
}
