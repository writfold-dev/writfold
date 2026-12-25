//! A link swapped in between the judgement and the opening leads nowhere.
use super::*;
use std::os::unix::fs::symlink;
use writfold_harness::id::CallId;
use writfold_harness::tool::{Kind, Status, Tool};
use writfold_harness::wants::Want;

type TestResult = Result<(), String>;

fn said(why: std::io::Error) -> String {
    why.to_string()
}

fn call(tool: &str, kind: Kind, subject: &Path, args: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: tool.into(),
        kind,
        subject: subject.display().to_string(),
        args: args.into(),
    }
}

/// What `permit` holds for `act` on exactly `real`.
fn holds(act: Act, real: &Path) -> Allowed {
    let mut allowed = Allowed::none();
    allowed.held.push(Want::new(act, At::Beyond, parts(real)));
    allowed
}

#[test]
fn a_link_swapped_in_after_the_judgement_is_not_followed() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("beyond-swap").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    let (tree, judged, other) = (root.join("tree"), root.join("judged"), root.join("other"));
    for folder in [&tree, &judged, &other] {
        std::fs::create_dir(folder).map_err(said)?;
    }
    let (file, secret) = (judged.join("f"), other.join("f"));
    std::fs::write(&file, "one\n").map_err(said)?;
    std::fs::write(&secret, "secret\n").map_err(said)?;
    let read = crate::tools::Read {
        work: Default::default(),
        tree: tree.clone(),
        trees: Default::default(),
        seen: Default::default(),
        retained: Default::default(),
        pins: Default::default(),
    };
    let wanted = call("read", Kind::Read, &file, "");
    let run = |allowed: &Allowed| read.run(&wanted, allowed, &mut |_| {});
    assert_eq!(run(&holds(Act::Read, &file)).status, Status::Ok);
    // The judged folder becomes a link to another one.
    std::fs::rename(&judged, root.join("gone")).map_err(said)?;
    symlink(&other, &judged).map_err(said)?;
    let done = run(&holds(Act::Read, &file));
    assert!(
        done.status == Status::Error && !done.text.contains("secret"),
        "{}",
        done.text
    );
    // Nor when the swap comes between the resolving and the opening.
    assert!(open(&file).is_err());
    assert!(folder_of(&judged.join("new")).is_err());
    let edit = crate::tools::Edit {
        work: Default::default(),
        tree: tree.clone(),
        trees: Default::default(),
        kb: tree,
        seen: Default::default(),
    };
    let new = call(
        "edit",
        Kind::Write,
        &judged.join("new"),
        r#"{"create":"x"}"#,
    );
    let done = edit.run(&new, &holds(Act::Write, &judged.join("new")), &mut |_| {});
    assert_eq!(done.status, Status::Error, "{}", done.text);
    assert!(!other.join("new").exists());
    Ok(())
}
