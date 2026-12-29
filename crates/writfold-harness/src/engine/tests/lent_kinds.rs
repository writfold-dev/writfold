//! A call's kind lends no right (#1431).
use super::lent::{
    boxed, engine, judged, lent, settled, without_network, without_two, writes_and_reaches,
};
use super::modes::{network, ran};
use crate::event::Answer;
use crate::id::AgentId;
use crate::tool::Kind;
use writfold_core::native::{approval::Standing, authority::Act};

const MAIN: AgentId = AgentId::MAIN;

/// The kind of the call names no right: a child that may ask about commands
/// is not asked for what a command needs, and the line names what to name.
#[test]
fn the_kind_of_a_call_lends_nothing() {
    let write = super::modes::wanted("run", Kind::Shell, "cargo fmt", r#"{"write":true}"#);
    let push = super::modes::wanted("run", Kind::Shell, "git push origin x", "{}");
    let cases = [(network(), "network"), (write, "write"), (push, "publish")];
    for (call, right) in cases {
        let mut engine = engine(Standing::Held);
        let child = without_two(&mut engine, &["shell"]);
        if let Some(state) = engine.agents.get_mut(&child) {
            state.drop_act(Act::Publish);
            state.drop_act(Act::Push);
        }
        let mut out = judged(&mut engine, child, call);
        super::ask::pass_all(&mut engine, &mut out);
        assert!(boxed(&out).is_none() && !ran(&out), "{right}: {out:?}");
        let why = format!("{out:?}");
        let line = format!("holds no {right} grant and may not ask");
        assert!(why.contains(&line), "{right}: {why}");
    }
}

/// A question about something the child holds goes by the call's kind, and
/// the refusal names that, not a right the spawn may have named already.
#[test]
fn a_question_about_a_held_right_names_the_kind_to_add() {
    let mut engine = engine(Standing::Ask);
    let child = without_network(&mut engine, MAIN, 1, true);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.give_act(Act::Reach);
        state.give_act(Act::Fetch);
    }
    let out = judged(&mut engine, child, network());
    assert!(boxed(&out).is_none() && !ran(&out), "{out:?}");
    let why = format!("{out:?}");
    assert!(
        why.contains("name `shell` in the spawn's `askable`"),
        "{why}"
    );
}

/// Naming one of two rights the call lacks is not enough, and the line names
/// the other.
#[test]
fn a_call_that_lacks_two_rights_needs_both_named() {
    for (named, other) in [("network", "write"), ("write", "network")] {
        let mut engine = engine(Standing::Held);
        let child = without_two(&mut engine, &[named]);
        let out = judged(&mut engine, child, writes_and_reaches());
        assert!(boxed(&out).is_none() && !ran(&out), "{named}: {out:?}");
        let why = format!("{out:?}");
        let line = format!("holds no {other} grant and may not ask");
        assert!(why.contains(&line), "{named}: {why}");
    }
}

/// The right alone is enough to name, and a call that lacks nothing still
/// goes by its kind.
#[test]
fn a_child_that_names_the_right_is_asked() {
    let mut engine = engine(Standing::Ask);
    let child = without_network(&mut engine, MAIN, 1, false);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.askable.extend([Act::Reach, Act::Fetch]);
    }
    let out = judged(&mut engine, child, network());
    assert!(lent(&out), "{out:?}");
    settled(&mut engine, 1, Answer::Once);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.give_act(Act::Reach);
        state.give_act(Act::Fetch);
    }
    let out = judged(&mut engine, child, network());
    assert!(boxed(&out).is_none() && !ran(&out), "{out:?}");
}
