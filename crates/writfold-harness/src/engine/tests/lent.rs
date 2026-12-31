//! What a child was not given it is asked for, one call at a time: no
//! session approval answers it and its box offers none (#1350).
use super::ask::answer;
use super::batch::{started, waits};
use super::children::spawned;
use super::modes::{network, permit, ran};
use crate::detail::Detail;
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Mode, PlannedCommit, Shown, View, Wanted, WorkPlace};
use crate::id::{AgentId, CallId};
use crate::site::Verdict;
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use writfold_core::native::{approval::Standing, authority::Act, commit::Place};

const MAIN: AgentId = AgentId::MAIN;

pub(super) fn engine(network: Standing) -> Engine {
    started().with_standings(Standings::default().says(&[(Reach::Network, network)]))
}

/// A child of `parent` without the network, which may ask if `askable`.
pub(super) fn without_network(
    engine: &mut Engine,
    parent: AgentId,
    call: u64,
    askable: bool,
) -> AgentId {
    let child = spawned(engine, parent, CallId(call));
    returned(engine, CallId(call));
    if let Some(state) = engine.agents.get_mut(&child) {
        state.drop_act(Act::Reach);
        state.drop_act(Act::Fetch);
        if askable {
            state.askable.extend([Act::Reach, Act::Fetch]);
        } else {
            state
                .askable
                .retain(|act| !matches!(act, Act::Reach | Act::Fetch));
        }
    }
    child
}

pub(super) fn judged(engine: &mut Engine, agent: AgentId, call: Wanted) -> Vec<Command> {
    let mut out = engine.step(Event::ModelCalls {
        agent,
        calls: vec![call],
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
    out
}

pub(super) fn boxed(out: &[Command]) -> Option<(Detail, bool)> {
    out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, argv, .. }) => {
            Some(((**detail).clone(), argv.is_some()))
        }
        _ => None,
    })
}

fn covered(out: &[Command]) -> bool {
    format!("{out:?}").contains("covered by a session approval")
}

/// The box of a lent right: it says whose it is and has no session form.
pub(super) fn lent(out: &[Command]) -> bool {
    boxed(out).is_some_and(|(detail, session)| {
        !session
            && detail.offered.is_empty()
            && detail.once.iter().any(|row| row.contains("this call only"))
    })
}

/// The call returns, and what follows it is judged.
pub(super) fn returned(engine: &mut Engine, call: CallId) {
    let mut out = engine.step(Event::ToolReturned {
        call,
        outcome: super::batch::ok("done"),
    });
    super::ask::pass_all(engine, &mut out);
}

/// The `n`th request is answered and its call returns.
pub(super) fn settled(engine: &mut Engine, n: u64, with: Answer) {
    let given = answer(engine, n, with);
    let after = engine.step(given);
    if let Some(permit) = permit(&after) {
        returned(engine, permit.call().id);
    }
}

#[test]
fn a_child_is_asked_and_the_yes_is_for_that_call() {
    let mut engine = engine(Standing::Held);
    let child = without_network(&mut engine, MAIN, 1, true);
    let out = judged(&mut engine, child, network());
    assert!(lent(&out) && !ran(&out), "{out:?}");
    // The session holds the network, so nobody but the parent asks.
    let rows = boxed(&out).map(|(detail, _)| detail.asks);
    assert_eq!(rows, Some(Vec::new()), "{out:?}");
    let given = answer(&engine, 1, Answer::Once);
    let after = engine.step(given);
    let yes = permit(&after).map(|permit| (permit.call().id, permit.allowed().answered));
    assert!(yes.is_some_and(|(_, answered)| answered), "{after:?}");
    returned(&mut engine, yes.map_or(CallId(0), |(call, _)| call));
    // The next one is asked again.
    let next = judged(&mut engine, child, network());
    assert!(lent(&next) && !ran(&next), "{next:?}");
}

#[test]
fn no_session_approval_answers_a_lent_right() {
    let mut engine = engine(Standing::Ask);
    judged(&mut engine, MAIN, network());
    settled(&mut engine, 1, Answer::Session);
    let child = without_network(&mut engine, MAIN, 2, true);
    let out = judged(&mut engine, child, network());
    assert!(!covered(&out) && !ran(&out) && lent(&out), "{out:?}");
}

#[test]
fn a_session_answer_to_a_lent_box_keeps_nothing() {
    let mut engine = engine(Standing::Ask);
    let child = without_network(&mut engine, MAIN, 1, true);
    let out = judged(&mut engine, child, network());
    assert!(lent(&out), "{out:?}");
    settled(&mut engine, 1, Answer::Session);
    // The session's own agent holds the network and is asked: nothing was
    // remembered.
    let out = judged(&mut engine, MAIN, network());
    assert!(boxed(&out).is_some() && !covered(&out), "{out:?}");
}

#[test]
fn a_childs_child_asks_for_itself() {
    let mut engine = engine(Standing::Held);
    let child = without_network(&mut engine, MAIN, 1, true);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.askable.push(Act::Spawn);
    }
    let grandchild = without_network(&mut engine, child, 2, true);
    judged(&mut engine, child, network());
    settled(&mut engine, 1, Answer::Once);
    let out = judged(&mut engine, grandchild, network());
    assert!(lent(&out) && !ran(&out), "{out:?}");
}

#[test]
fn a_files_no_is_not_asked_past() {
    let mut engine = engine(Standing::Off);
    let child = without_network(&mut engine, MAIN, 1, true);
    let out = judged(&mut engine, child, network());
    assert!(boxed(&out).is_none() && !ran(&out), "{out:?}");
}

#[test]
fn an_answer_does_not_outlive_a_switch_to_open() {
    let mut engine = engine(Standing::Held);
    engine.step(Event::AllowOpen { keep: false });
    let child = without_network(&mut engine, MAIN, 1, true);
    let out = judged(&mut engine, child, network());
    let given = answer(&engine, 1, Answer::Once);
    let after = engine.step(given);
    let dispatched = permit(&after);
    engine.step(Event::Mode(Mode::Open));
    let start = dispatched.map(|permit| engine.at_start(permit.call()));
    assert!(
        matches!(start, Some(crate::engine::AtStart::Refuse(ref why)) if why.contains("in open nothing is asked")),
        "{out:?} {start:?}"
    );
}

#[test]
fn a_child_that_may_not_ask_is_refused_in_every_mode() {
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
        let mut engine = engine(Standing::Held);
        engine.step(Event::AllowOpen { keep: false });
        engine.step(Event::Mode(mode));
        let child = without_network(&mut engine, MAIN, 1, false);
        let out = judged(&mut engine, child, network());
        assert!(boxed(&out).is_none() && !ran(&out), "{mode:?}: {out:?}");
        let why = format!("{out:?}");
        let said = match mode {
            Mode::Open => "in open nothing is asked",
            _ => "may not ask the operator",
        };
        assert!(why.contains(said), "{mode:?}: {why}");
    }
}

/// A child without write and without the network, naming `names`.
pub(super) fn without_two(engine: &mut Engine, names: &[&str]) -> AgentId {
    let child = without_network(engine, MAIN, 1, false);
    if let (Some(state), Some(named)) = (
        engine.agents.get_mut(&child),
        crate::profile::acts_named(names.iter().copied()),
    ) {
        state.drop_act(Act::Write);
        state.askable = named;
    }
    child
}

pub(super) fn writes_and_reaches() -> Wanted {
    super::modes::wanted(
        "run",
        Kind::Shell,
        "curl -o a x.dev",
        r#"{"network":true,"write":true,"why":"x"}"#,
    )
}

/// The box names every right the yes lends.
#[test]
fn a_box_names_every_right_it_lends() {
    let mut engine = engine(Standing::Held);
    let child = without_two(&mut engine, &["write", "network"]);
    let out = judged(&mut engine, child, writes_and_reaches());
    let rows = boxed(&out)
        .map(|(detail, _)| detail.once)
        .unwrap_or_default();
    let said = "was started without write and the network:";
    assert!(rows.iter().any(|row| row.contains(said)), "{out:?}");
}

/// What the child lacks may change between a call's dispatch and its start:
/// the refusal there speaks of rights, not of the free run as one.
#[test]
fn a_free_run_refused_at_its_start_says_why() {
    let mut engine = engine(Standing::Held);
    let spawn = super::modes::wanted(
        "spawn",
        Kind::Spawn,
        "fixer",
        r#"{"task":"fix","write":true}"#,
    );
    let mut started = judged(&mut engine, MAIN, spawn);
    let child = started.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    });
    let child = child.unwrap_or(MAIN);
    super::ask::pass_all(&mut engine, &mut started);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.lacks.clear();
        state.askable = crate::profile::all_acts();
    }
    let out = judged(&mut engine, child, super::modes::outside());
    assert!(boxed(&out).is_some(), "{out:?}");
    let given = answer(&engine, 1, Answer::Once);
    let after = engine.step(given);
    let dispatched = permit(&after);
    if let Some(state) = engine.agents.get_mut(&child) {
        state.drop_act(Act::Reach);
        state.drop_act(Act::Fetch);
    }
    let why = dispatched.and_then(|permit| match engine.at_start(permit.call()) {
        crate::engine::AtStart::Refuse(why) => Some(why),
        _ => None,
    });
    assert!(
        why.as_ref().is_some_and(|why| why
            .contains("was not given the network, so it has no command outside the sandbox")),
        "{after:?} {why:?}"
    );
}

/// A rule that does ask about a lent call is still said beside the right.
#[test]
fn a_rule_that_asks_is_said_on_a_lent_box() {
    let mut engine = engine(Standing::Held);
    let child = without_network(&mut engine, MAIN, 1, true);
    let mut out = engine.step(Event::ModelCalls {
        agent: child,
        calls: vec![network()],
    });
    let mut rule = Verdict::deny("a rule asks", "");
    rule.decision = writfold_core::guard::Decision::Ask.into();
    rule.fix = None;
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: rule.clone(),
        }));
    }
    let said = boxed(&out).map(|(detail, _)| (detail.owed, detail.once.len()));
    let owed = Some(("a rule asks".to_owned(), None));
    assert_eq!(said, Some((owed, 1)), "{out:?}");
}

/// With nobody to ask, the refusal still says what the child was not given.
#[test]
fn with_no_operator_the_refusal_names_the_missing_grant() {
    for (askable, said) in [(true, "no operator to ask"), (false, "may not ask")] {
        let mut engine = engine(Standing::Held).without_operator();
        let child = without_network(&mut engine, MAIN, 1, askable);
        let out = judged(&mut engine, child, network());
        assert!(boxed(&out).is_none() && !ran(&out), "{out:?}");
        let why = format!("{out:?}");
        assert!(why.contains("holds no network grant"), "{why}");
        assert!(why.contains(said), "{why}");
    }
}

/// Nor does an approval of a branch cover a child's commit there, and no box
/// about one offers the branch. Core's commit verdict refuses such a child
/// before either could be reached, so both are asked of the engine directly.
#[test]
fn no_branch_approval_covers_a_childs_commit() {
    let mut engine = started().with_standings(super::kept::nothing_said());
    judged(&mut engine, MAIN, commit("one"));
    settled(&mut engine, 1, Answer::Session);
    let child = spawned(&mut engine, MAIN, CallId(2));
    if let Some(state) = engine.agents.get_mut(&child) {
        state.drop_act(Act::Commit);
        state.askable.push(Act::Commit);
    }
    let out = judged(&mut engine, child, commit("two"));
    // Without commit, the child is asked (not passed by the parent's branch approval).
    assert!(!ran(&out), "{out:?}");
    let judged_call = out.iter().find_map(|command| match command {
        Command::Consult { call, .. } => call.clone(),
        _ => None,
    });
    assert!(
        judged_call.is_some(),
        "the child's call was not judged: {out:?}"
    );
    let Some(call) = judged_call else {
        return;
    };
    assert!(engine.branch_covered(&call), "the approval is in force");
    assert_eq!(engine.covered_now(&call), []);
    let branch = |lent: &[&str]| engine.boxed(child, &call, None, lent).commit?.branch;
    assert_eq!(branch(&["commit"]), None);
    // Nor without the marker: the child's own grants speak of the commit.
    assert_eq!(branch(&[]), None);
}

/// A box about what the child lacks offers no folder for the session either.
#[test]
fn a_lent_box_offers_no_folder() {
    let mut engine = started().with_standings(Standings::default().says(&[
        (Reach::Network, Standing::Held),
        (Reach::Folders, Standing::Ask),
    ]));
    let call = || {
        let mut call = super::modes::wanted(
            "run",
            Kind::Shell,
            "curl x.dev",
            r#"{"network":true,"read":["/data"]}"#,
        );
        call.shows = vec![Shown {
            path: "/data".into(),
            write: false,
            signin: false,
            place: WorkPlace {
                holds_home: false,
                holds_tree: false,
                sign_in: false,
                tool_root: false,
                reserved: false,
                unlooked: false,
            },
            repos: 0,
            own: false,
        }];
        call
    };
    let out = judged(&mut engine, MAIN, call());
    let offered = boxed(&out).map(|(detail, _)| detail.offered);
    assert!(
        offered.is_some_and(|folders| !folders.is_empty()),
        "{out:?}"
    );
    settled(&mut engine, 1, Answer::Once);
    let child = without_network(&mut engine, MAIN, 2, true);
    let out = judged(&mut engine, child, call());
    assert!(lent(&out), "{out:?}");
}

fn commit(message: &str) -> Wanted {
    let mut wanted = super::batch::want("commit", Kind::Commit, message);
    wanted.args = format!("{{\"message\":{message:?}}}");
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("fix/x".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: vec![Place::Inside],
        files: vec![("a".into(), "+1 -0".into())],
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: None,
        forward: None,
        proposal: None,
    }));
    wanted
}
