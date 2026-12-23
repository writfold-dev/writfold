//! What the engine gives the kernel is what was asked, approved and held.
use super::*;
use crate::event::Shown;
use crate::tool::Kind;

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

/// A yes to the network is a yes to nothing else.
#[test]
fn each_rung_is_approved_only_when_the_box_named_it() {
    let only = |write, network, folders| Approved {
        write,
        network,
        folders,
        outside: false,
    };
    let of = |args: &str| approved(&call(args, Vec::new()));
    let network = r#"{"background":true,"network":true}"#;
    assert_eq!(of(network), only(false, true, false));
    let both = r#"{"network":true,"write":true}"#;
    assert_eq!(of(both), only(true, true, false));
    assert_eq!(of(r#"{"read":["~/.cargo"]}"#), only(false, false, true));
    // A write in the tree asks nobody, so nobody approved it.
    assert_eq!(of(r#"{"write":true}"#), only(false, false, false));
}

#[test]
fn an_agent_never_granted_a_write_is_a_read_only_worker() {
    let mut grants = crate::engine::ROOT_GRANTS;
    assert_eq!(worker(grants), Worker::Writer);
    grants.write = false;
    assert_eq!(worker(grants), Worker::ReadOnly);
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
