use super::{instead, next};
use crate::{
    id::{AgentId, CallId},
    tool::{Call, Kind},
};

fn run(subject: &str, args: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: subject.into(),
        args: args.into(),
    }
}

#[test]
fn the_row_names_what_would_do_and_is_empty_where_nothing_is_known() {
    let plain = r#"{"outside":true}"#;
    for (subject, args, row) in [
        (
            "git -C ~/src/harbor-docs worktree add ../docs-fix",
            plain,
            "make ~/src/harbor-docs a work folder, and use the worktree tool",
        ),
        ("git worktree add ../x", plain, "use the worktree tool"),
        (
            "git -c a.b=c commit -m \"x; y\"",
            plain,
            "use the commit tool",
        ),
        (
            "python3 fix.py",
            r#"{"outside":true,"write":["~/src/docs"]}"#,
            "make ~/src/docs a work folder",
        ),
        (
            "ls /opt/sdk",
            r#"{"outside":true,"read":["/opt/sdk"]}"#,
            "ask to read /opt/sdk, without leaving the sandbox",
        ),
        ("find ~ -name x", r#"{"outside":true,"read":["~"]}"#, ""),
        ("ls", r#"{"outside":true,"read":["/a","/b"]}"#, ""),
        ("docker compose up", plain, ""),
        ("git push origin main", plain, "use the push tool"),
        ("git stash", plain, ""),
        ("git -C ../docs log", plain, ""),
        ("git worktree list", plain, ""),
    ] {
        assert_eq!(instead(&run(subject, args)), row, "{subject} {args}");
    }
}

#[test]
fn a_refusal_names_the_smaller_rung_when_the_call_named_folders() {
    assert_eq!(
        next(r#"{"outside":true,"read":["/a","/b"]}"#).as_deref(),
        Some(r#"ask again without "outside", with "read": ["/a", "/b"]"#)
    );
    assert_eq!(
        next(r#"{"outside":true,"read":["/a"],"write":["~/d"]}"#).as_deref(),
        Some(
            r#"ask again without "outside", with "read": ["/a"] and "write": ["~/d"]; the operator can make a folder to write a work folder"#
        )
    );
    assert_eq!(next(r#"{"outside":true,"write":true}"#), None);
    assert_eq!(next(r#"{"read":["/a"]}"#), None);
}

/// Why no box shows `git commit` outside the sandbox: it is refused before.
#[test]
fn a_typed_commit_is_refused_before_any_box() {
    let line = "git -C ~/src/harbor-docs commit -am \"Say 5 ms in the guide\"";
    assert!(crate::standings::commits_by_hand(line));
}

#[test]
fn a_folder_that_is_a_work_folder_already_is_not_to_be_made_one() {
    let mut row = "make /x a work folder, and use the commit tool".to_owned();
    super::in_work_already(&mut row);
    assert_eq!(
        row,
        "leave out \"outside\": /x is a work folder, and use the commit tool"
    );
    let mut read = "ask to read /x, without leaving the sandbox".to_owned();
    super::in_work_already(&mut read);
    assert_eq!(read, "ask to read /x, without leaving the sandbox");
}
