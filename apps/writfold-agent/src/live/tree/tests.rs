//! What Git says, read; a Git that never answers; and when it is asked.
use super::*;
use std::process::Command;

/// [`heard`] of `command`, started.
fn said(command: &mut Command) -> Tree {
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    heard(command.spawn().ok(), LIMIT)
}
use std::time::Instant;
use writfold_harness::{id::AgentId, tool::Status, turn::Ended};

fn tree(changed: u64, ahead: u64, behind: u64) -> Tree {
    Tree::Counted {
        changed,
        ahead,
        behind,
    }
}

#[test]
fn the_counts_are_gits() {
    let head = "# branch.oid 4f2a91c\0# branch.head main\0";
    let changed = "1 .M N... 100644 100644 100644 a b src/a.rs\0";
    for (said, want) in [
        (head.to_owned(), tree(0, 0, 0)),
        (format!("{head}{changed}"), tree(1, 0, 0)),
        (format!("{head}? new\0? dir/\0"), tree(2, 0, 0)),
        (
            format!("{head}# branch.upstream origin/main\0# branch.ab +2 -1\0{changed}"),
            tree(1, 2, 1),
        ),
        // An unborn branch, and paths with a space and a line end.
        (
            "# branch.oid (initial)\0# branch.head main\0? a b\0? c\nd\0".to_owned(),
            tree(2, 0, 0),
        ),
        // A rename is one path, whatever its old name looks like.
        (
            format!("{head}2 R. N... 1 1 1 a b R100 new\0? old\0{changed}"),
            tree(2, 0, 0),
        ),
        (
            "# branch.oid 4f2a91c\0# branch.head (detached)\0u UU N... x\0".to_owned(),
            tree(1, 0, 0),
        ),
    ] {
        assert_eq!(counted(&said), want, "{said:?}");
    }
}

#[test]
fn a_git_that_does_not_answer_is_ended_and_said() {
    let mut slow = Command::new("sleep");
    slow.arg("30").stdout(Stdio::piped());
    let begun = Instant::now();
    let slow = slow.spawn().ok();
    assert_eq!(heard(slow, Duration::from_millis(100)), Tree::Uncounted);
    assert!(begun.elapsed() < Duration::from_secs(10));
    let none = &mut Command::new("writfold-no-such-program");
    assert_eq!(said(none), Tree::Unknown);
    assert_eq!(said(&mut Command::new("false")), Tree::Unknown);
}

#[test]
fn it_is_asked_after_a_call_that_can_change_the_tree_and_at_a_turns_end() {
    let (ask, mut asked) = mpsc::unbounded_channel();
    let mut watch = Watch {
        ask,
        open: BTreeSet::new(),
        _scope: Scope::new(),
    };
    let agent = AgentId::MAIN;
    let mut asks = |views: &[View]| {
        watch.follow(views);
        let mut count = 0;
        while asked.try_recv().is_ok() {
            count += 1;
        }
        count
    };
    let started = |id, tool: &str| View::CallStarted {
        agent,
        call: CallId(id),
        tool: tool.to_owned(),
        subject: String::new(),
    };
    let finished = |id| View::CallFinished {
        pictures: Vec::new(),
        call: CallId(id),
        status: Status::Ok,
        trailer: String::new(),
        did: Vec::new(),
    };
    assert_eq!(asks(&[started(1, "read"), finished(1)]), 0);
    assert_eq!(asks(&[started(2, "run"), started(3, "edit")]), 0);
    assert_eq!(asks(&[finished(2), finished(3)]), 1);
    let how = Ended::Settled;
    assert_eq!(asks(&[View::TurnEnded { agent, how }]), 1);
    assert_eq!(asks(&[]), 0);
}

/// The reading runs outside the sandbox, so a repository's configuration
/// must not start a program through it.
#[test]
fn the_repositorys_configuration_starts_no_program() -> std::io::Result<()> {
    let dir = writfold_runtime::testdir::Dir::new("tree")?;
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(&*dir).args(args).status();
    git(&["init", "-q"])?;
    let mark = dir.join(".git/ran");
    let hook = format!("touch '{}'; false", mark.display());
    git(&["config", "core.fsmonitor", &hook])?;
    std::fs::write(dir.join("new"), "x")?;
    let git = command(&dir).map_err(std::io::Error::other)?;
    assert_eq!(read(git, LIMIT), tree(1, 0, 0));
    assert!(!mark.exists());
    Ok(())
}
