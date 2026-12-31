//! Unit tests for verdict-aware parallel independence (`native::batch::apart`, #1748).
use super::*;
use crate::id::{AgentId, CallId};
use crate::tool::Kind;

fn base_spec(tree: Tree) -> CallSpec {
    CallSpec {
        tree,
        writes_tree: false,
        writes_box: false,
        writes_kb: false,
        writes_freshness: false,
        uncontained: false,
        serial: false,
        is_compose: false,
        reads: Vec::new(),
        writes: Vec::new(),
        verdict_reads: Vec::new(),
    }
}

fn read_spec(agent: AgentId, tree: Tree, path: &str, verdict_reads: &[&str]) -> CallSpec {
    CallSpec {
        reads: vec![Cell::File(tree, path.into())],
        writes: vec![Cell::ReadLedger(agent, path.into())],
        verdict_reads: verdict_reads.iter().map(|s| (*s).to_owned()).collect(),
        ..base_spec(tree)
    }
}

fn edit_spec(tree: Tree, path: &str) -> CallSpec {
    CallSpec {
        writes_tree: true,
        writes_freshness: true,
        reads: vec![Cell::File(tree, path.into())],
        writes: vec![Cell::File(tree, path.into())],
        ..base_spec(tree)
    }
}

fn shell_spec(tree: Tree, writes_box: bool) -> CallSpec {
    CallSpec {
        writes_tree: writes_box,
        writes_box,
        writes_freshness: writes_box,
        reads: vec![Cell::TreeWhole(tree)],
        writes: if writes_box {
            vec![Cell::TreeWhole(tree)]
        } else {
            Vec::new()
        },
        ..base_spec(tree)
    }
}

/// Wiring witness for `writfold_core.native.batch.apart` (#1748):
/// bypassing `apart` lets a verdict-read conflict or a writing command run concurrently.
#[test]
fn verdict_read_conflict_and_writing_command_are_not_apart() {
    let edit_a = edit_spec(Tree::Shared, "src/a.rs");
    let read_b_verdict_a = read_spec(AgentId::MAIN, Tree::Shared, "src/b.rs", &["src/a.rs"]);
    assert!(
        !specs_apart(&edit_a, &read_b_verdict_a),
        "edit of A and read of B whose verdict read A must NOT be apart"
    );
    // Symmetric check (planted mistake: checking only one side must fail).
    assert!(
        !specs_apart(&read_b_verdict_a, &edit_a),
        "apart must be symmetric when active call's verdict reads candidate's write"
    );
    // A command that may write runs alone in its tree.
    let write_cmd = shell_spec(Tree::Shared, true);
    let plain_read = read_spec(AgentId::MAIN, Tree::Shared, "src/b.rs", &[]);
    assert!(
        !specs_apart(&write_cmd, &plain_read),
        "a command that may write must run alone in its tree"
    );
    assert!(!specs_apart(&plain_read, &write_cmd));
}

#[test]
fn disjoint_reads_and_readonly_commands_are_apart() {
    let r1 = read_spec(AgentId::MAIN, Tree::Shared, "src/a.rs", &[]);
    let r2 = read_spec(AgentId::MAIN, Tree::Shared, "src/b.rs", &[]);
    let ro_cmd = shell_spec(Tree::Shared, false);
    assert!(specs_apart(&r1, &r2));
    assert!(specs_apart(&r1, &ro_cmd));
    assert!(specs_apart(&ro_cmd, &shell_spec(Tree::Shared, false)));
    // Disjoint edits with no shared verdict reads are apart.
    let e1 = edit_spec(Tree::Shared, "src/a.rs");
    let e2 = edit_spec(Tree::Shared, "src/b.rs");
    assert!(specs_apart(&e1, &e2));
    // Writing command in Tree::Own(1) is apart from a read in Tree::Shared.
    let own_cmd = shell_spec(Tree::Own(1), true);
    assert!(specs_apart(&own_cmd, &r1));
}

#[test]
fn same_file_reads_same_file_edits_and_freshness_verdict_serialize() {
    let r1 = read_spec(AgentId::MAIN, Tree::Shared, "src/a.rs", &[]);
    let r2 = read_spec(AgentId::MAIN, Tree::Shared, "src/a.rs", &[]);
    assert!(
        !specs_apart(&r1, &r2),
        "two reads of the same file by the same agent run in order"
    );
    // Two different agents reading the same file are apart.
    let r_child = read_spec(AgentId(1), Tree::Shared, "src/a.rs", &[]);
    assert!(specs_apart(&r1, &r_child));
    // Two edits of the same file are never apart.
    let e1 = edit_spec(Tree::Shared, "src/a.rs");
    let e2 = edit_spec(Tree::Shared, "src/a.rs");
    assert!(!specs_apart(&e1, &e2));
    // An edit and a read whose verdict read checkpoint.fresh are NOT apart.
    let r_fresh = read_spec(
        AgentId::MAIN,
        Tree::Shared,
        "src/b.rs",
        &["ledger:checkpoint.fresh"],
    );
    assert!(!specs_apart(&e1, &r_fresh));
    assert!(!specs_apart(&r_fresh, &e1));
}

#[test]
fn ask_and_emit_never_run_concurrently() {
    let (engine, _) = Engine::new();
    let ask_call = Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "ask".into(),
        kind: Kind::Ask,
        subject: "which?".into(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let pub_call = Call {
        id: CallId(2),
        agent: AgentId::MAIN,
        tool: "publish".into(),
        kind: Kind::Publish,
        subject: "c1".into(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let allowed = Allowed::host(Vec::new());
    let ask_spec = classify(&ask_call, &allowed, &engine);
    let pub_spec = classify(&pub_call, &allowed, &engine);
    let r = read_spec(AgentId::MAIN, Tree::Shared, "src/a.rs", &[]);
    assert!(!specs_apart(&ask_spec, &r));
    assert!(!specs_apart(&pub_spec, &r));
}
