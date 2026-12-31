//! Authority table rows for `push` (#858), `forward` (#1313), and `merge` (#1738).
use super::{Row, row};
use writfold_harness::event::{PlannedCommit, PlannedForward, PlannedPush};
use writfold_harness::tool::Kind;

pub(super) fn rows() -> [Row; 3] {
    let mut push = row(
        "push",
        "push",
        Kind::Push,
        "up/work",
        "{\"branch\":\"work\",\"remote\":\"up\"}".into(),
    );
    push.wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("work".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: Some(PlannedPush {
            remote: "up".into(),
            url: "https://example.invalid/repo.git".into(),
            branch: "work".into(),
            tip: "4f2a91c0".into(),
            branch_exists: true,
            remote_exists: true,
            commits: vec![("4f2a91c".into(), "a change".into())],
        }),
        forward: None,
        proposal: None,
    }));
    let mut forward = row(
        "forward",
        "forward",
        Kind::Forward,
        "main",
        "{\"to\":\"main\"}".into(),
    );
    forward.wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("work".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: None,
        forward: Some(PlannedForward {
            folder: "/r/repo".into(),
            branch: "work".into(),
            from: "4f2a91c0".into(),
            to: "9b1e2d3f".into(),
            target: "main".into(),
            commits: vec![("9b1e2d3".into(), "advance".into())],
        }),
        proposal: None,
    }));
    let mut merge = row(
        "merge",
        "merge",
        Kind::Forward,
        "main",
        "{\"how\":\"forward\",\"to\":\"main\"}".into(),
    );
    merge.wanted.commit = forward.wanted.commit.clone();
    [push, forward, merge]
}
