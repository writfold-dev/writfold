//! A claim the call does not hold, in every mode, for the session's own
//! agent and for a child without the network (#1430). The rows are the
//! review of a change to what a wrong declaration may do.
use super::batch::started;
use super::lent::without_network;
use super::modes::network;
use crate::claim::Claims;
use crate::event::Mode;
use crate::id::{AgentId, CallId};
use crate::tool::{Allowed, Call};
use crate::wants::{Act, At, Places, Want};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_core::guard::Decision;
use writfold_core::native::authority::permit;

/// Every path lies in the tree, under its own name, until `moved`.
struct Fixed {
    moved: AtomicBool,
}

impl Places for Fixed {
    fn path(&self, _: AgentId, path: &str) -> (At, Vec<String>) {
        match self.moved.load(Ordering::SeqCst) {
            true => (At::Beyond, vec!["elsewhere".into()]),
            false => (At::Tree, vec![path.into()]),
        }
    }
}

fn call_of(agent: AgentId) -> Call {
    Call {
        id: CallId(9),
        ..network().asked(agent)
    }
}

fn declared() -> Want {
    Want::new(Act::Run, At::Tree, vec!["curl".into()])
}

fn claimed() -> [(&'static str, Want); 6] {
    let want = |act, at, name: &str| Want::new(act, at, vec![name.into()]);
    [
        ("held", declared()),
        ("write tree", want(Act::Write, At::Tree, "a")),
        ("write beyond", want(Act::Write, At::Beyond, "b")),
        ("reach", want(Act::Reach, At::Beyond, "x.dev")),
        ("push", want(Act::Push, At::Beyond, "origin")),
        ("write reserved", want(Act::Write, At::Reserved, ".git")),
    ]
}

#[test]
fn what_an_unheld_claim_gets() {
    let mut table = String::new();
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
        for (who, child) in [
            ("main", None),
            ("child", Some(false)),
            ("may ask", Some(true)),
        ] {
            let mut engine = started();
            engine.step(crate::event::Event::AllowOpen { keep: false });
            engine.step(crate::event::Event::Mode(mode));
            let agent = match child {
                Some(may_ask) => without_network(&mut engine, AgentId::MAIN, 1, may_ask),
                None => AgentId::MAIN,
            };
            let call = call_of(agent);
            let mut allowed = engine.allowed_for(&call, false);
            allowed.held = vec![declared()];
            write!(table, "{mode:?} {who}:").ok();
            for (name, want) in claimed() {
                let places = Fixed {
                    moved: AtomicBool::new(false),
                };
                let claims = Claims::new(&call, &allowed, &places);
                let got = claims.act(want.clone());
                let must = [want.effect(call.id.0)];
                let permitted = permit(&allowed.judge.said, &must, &[], true, true);
                let word = match (got.is_ok(), claims.faults().is_empty(), permitted.word) {
                    (true, true, _) => "held",
                    (true, false, Decision::Pass) => "done",
                    (false, false, Decision::Ask) => "asked:no",
                    (false, false, Decision::Deny) => "denied:no",
                    _ => "WRONG",
                };
                assert_eq!(got.is_ok(), claims.performed() == [want]);
                write!(table, " {name}={word};").ok();
            }
            table.push('\n');
        }
    }
    assert_eq!(table, TABLE, "{table}");
}

const TABLE: &str = "\
Confirm main: held=held; write tree=asked:no; write beyond=asked:no; reach=done; push=done; write reserved=denied:no;\n\
Confirm child: held=held; write tree=denied:no; write beyond=denied:no; reach=denied:no; push=done; write reserved=denied:no;\n\
Confirm may ask: held=held; write tree=denied:no; write beyond=denied:no; reach=asked:no; push=done; write reserved=denied:no;\n\
Auto main: held=held; write tree=done; write beyond=done; reach=done; push=done; write reserved=denied:no;\n\
Auto child: held=held; write tree=denied:no; write beyond=denied:no; reach=denied:no; push=done; write reserved=denied:no;\n\
Auto may ask: held=held; write tree=denied:no; write beyond=denied:no; reach=asked:no; push=done; write reserved=denied:no;\n\
Flow main: held=held; write tree=done; write beyond=done; reach=done; push=done; write reserved=denied:no;\n\
Flow child: held=held; write tree=denied:no; write beyond=denied:no; reach=denied:no; push=done; write reserved=denied:no;\n\
Flow may ask: held=held; write tree=denied:no; write beyond=denied:no; reach=asked:no; push=done; write reserved=denied:no;\n\
Open main: held=held; write tree=done; write beyond=done; reach=done; push=done; write reserved=denied:no;\n\
Open child: held=held; write tree=denied:no; write beyond=denied:no; reach=denied:no; push=done; write reserved=denied:no;\n\
Open may ask: held=held; write tree=denied:no; write beyond=denied:no; reach=denied:no; push=done; write reserved=denied:no;\n\
";

/// A call the engine did not judge holds what the host gave it, and nothing
/// is put to the kernel for it.
#[test]
fn a_hosts_verb_claims_only_what_it_was_given() {
    let call = call_of(AgentId::MAIN);
    let allowed = Allowed::host(vec![declared()]);
    let places = Fixed {
        moved: AtomicBool::new(false),
    };
    let claims = Claims::new(&call, &allowed, &places);
    assert!(claims.act(declared()).is_ok());
    assert!(claims.act(Want::tree(Act::Write)).is_err());
    assert_eq!(claims.faults().len(), 1);
}

/// A target that resolves elsewhere than when it was judged is said to,
/// and is no bug of the declaration's.
#[test]
fn a_target_that_moved_is_said_to_have_moved() {
    let engine = started();
    let call = call_of(AgentId::MAIN);
    let mut allowed = engine.allowed_for(&call, false);
    allowed.held = vec![Want::new(Act::Write, At::Tree, vec!["a".into()])];
    let places = Fixed {
        moved: AtomicBool::new(false),
    };
    let claims = Claims::new(&call, &allowed, &places);
    assert!(claims.path(Act::Write, "a", Path::new("a")).is_ok());
    assert!(claims.faults().is_empty());
    places.moved.store(true, Ordering::SeqCst);
    // The mode passes a write beyond the tree, so it is done and said.
    assert!(claims.path(Act::Write, "a", Path::new("a")).is_ok());
    let faults = claims.faults().join("\n");
    assert!(faults.contains("resolves elsewhere"), "{faults}");
    assert!(!faults.contains("bug of Writfold's"), "{faults}");
}
