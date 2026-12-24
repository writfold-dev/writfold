//! What the engine gives the kernel is what was asked, approved and held.
use super::*;
use crate::event::Shown;
use crate::tool::{Kind, Rights};
use writfold_core::native::grants::Grants;
use writfold_core::native::run::Worker;

fn call(args: &str, shows: Vec<Shown>) -> Call {
    Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "npm run dev".into(),
        args: args.into(),
        net: false,
        shows,
    }
}

/// What a command left running and a foreground `run` are both admitted on:
/// a standing's clearance is no yes to a write, and no network without the
/// grant.
#[test]
fn a_clearance_is_not_the_operators_yes() {
    let rights = |answered| Rights {
        held: Grants {
            network: false,
            ..crate::engine::ROOT_GRANTS
        },
        answered,
    };
    let (worker, held, approved) = rights(false).admitted_on(true);
    assert_eq!(worker, Worker::Writer);
    assert!(!held.network && !approved.write && !approved.outside);
    assert!(!approved.network);
    let (.., approved) = rights(true).admitted_on(false);
    assert!(approved.write && approved.network && approved.folders && approved.outside);
}

#[test]
fn the_named_folders_are_the_calls_own() {
    let shown = |path: &str, write, signin| Shown {
        path: path.into(),
        write,
        signin,
    };
    let shows = vec![
        shown("/home/u/.config/gh", false, true),
        shown("/home/u/out", true, false),
    ];
    let told: Vec<(bool, bool, usize)> = (named(&call("{}", shows)).iter())
        .map(|one| (one.write, one.secret, one.path.len()))
        .collect();
    assert_eq!(told, [(false, true, 4), (true, false, 3)]);
}
