//! The commit's box and result (#853).
use super::super::{MAIN, Step, concat, finish, output, prompt, start};
use super::{ask, asking_with, reaching};
use writfold_harness::{event::View, tool::Status};
use writfold_harness_view::decide::Key;

/// A commit's box (#853): the message whole, the files, the parent and the
/// hooks that will not run.
fn committing() -> Vec<Step> {
    let subject = "Restore the 5 ms default";
    let message = format!(
        "{subject}\n\nThe loader rewrite (a41c9e2) changed the fallback to 50. D-014 says 5 ms."
    );
    let call = writfold_harness::tool::Call {
        tool: "commit".into(),
        kind: writfold_harness::tool::Kind::Commit,
        subject: subject.into(),
        args: format!("{{\"message\":{message:?}}}"),
        commit: Some(Box::new(writfold_harness::event::PlannedCommit {
            folder: None,
            branch: Some("fix/timeout-default".into()),
            fresh: None,
            parent: Some("4f2a91c0d1".into()),
            places: Vec::new(),
            files: vec![
                ("src/config.rs".into(), "+1 -1".into()),
                ("tests/slow.rs".into(), "+2 -1".into()),
            ],
            hooks: vec!["pre-commit".into()],
            barred: None,
            made: None,
            push: None,
            forward: None,
            proposal: None,
        })),
        ..reaching("")
    };
    let mut tape = asking_with(subject, &call);
    for step in &mut tape {
        if let Step::View(View::Asked { tool, .. }) = step {
            *tool = "commit".into();
        }
    }
    tape
}

pub fn all() -> Vec<(&'static str, Vec<Step>)> {
    let mut ticked = committing();
    ticked.extend([ask(Key::Digit(4)), ask(Key::Digit(4)), ask(Key::Digit(1))]);
    let result = vec![
        prompt("commit it"),
        start(MAIN, 1, "commit", "Restore the 5 ms default"),
        output(
            1,
            "77b2e10 Restore the 5 ms default\n2 files · +3 -2 · src/config.rs, tests/slow.rs\n\
             hooks not run: pre-commit\non fix/timeout-default · parent 4f2a91c",
        ),
        finish(1, Status::Ok, "complete · commit:77b2e10 · #2"),
    ];
    vec![
        ("ask_commit", concat(vec![committing()])),
        ("ask_commit_branch", concat(vec![ticked])),
        ("commit_result", concat(vec![result])),
    ]
}
