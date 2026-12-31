//! The two yeses a mode keeps (#1297): the network once a session in `flow`,
//! and commits once a branch in `auto`. A cell each: the yes covers the act
//! it named and nothing wider.
use super::batch::{ok, started, want};
use super::lent::{boxed, judged as judged_of, lent, settled, without_network};
use super::modes::{judged, network, ran, wanted};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Mode, PlannedCommit, Wanted};
use crate::id::AgentId;
use crate::site::Verdict;
use crate::standings::{Reach, Standings, Words};
use crate::tool::Kind;
use writfold_core::native::approval::Standing;

/// No file has said a word, as a session starts with the host's defaults.
pub(super) fn nothing_said() -> Standings {
    Standings {
        operator: Words::default(),
        ..Standings::default()
    }
}

fn sitting(mode: Mode, says: &[(Reach, Standing)]) -> Engine {
    let mut engine = started().with_standings(nothing_said().says(says));
    engine.step(Event::Mode(mode));
    engine
}

/// The yes the box of the network sends: for the session, naming no words.
fn yes(engine: &mut Engine, out: &[Command]) -> Vec<Command> {
    let request = engine.waiting().first().copied();
    let detail = boxed(out).map(|(detail, _)| detail).unwrap_or_default();
    let Some(request) = request else {
        return Vec::new();
    };
    let words = usize::from(!detail.network) * 2;
    engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Session,
        words,
        said: None,
        folders: false,
        digest: detail.digest,
    })
}

/// Ask for `call`, and finish it where it ran.
fn once(engine: &mut Engine, call: Wanted) -> Vec<Command> {
    judged(engine, call, Verdict::pass())
}

fn session_box(out: &[Command]) -> Option<bool> {
    boxed(out).map(|(detail, words)| {
        assert!(!(detail.network && words), "no words beside the session");
        detail.network
    })
}

fn finish(engine: &mut Engine, out: &[Command]) {
    for command in out {
        if let Command::Dispatch { permit } = command {
            let mut after = engine.step(Event::ToolReturned {
                call: permit.call().id,
                outcome: ok("done"),
            });
            super::ask::pass_all(engine, &mut after);
        }
    }
}

fn answered(engine: &mut Engine, call: Wanted) -> Vec<Command> {
    let out = once(engine, call);
    let after = yes(engine, &out);
    finish(engine, &after);
    after
}

#[test]
fn flow_asks_for_the_network_once_and_auto_does_not_read_the_yes() {
    let mut engine = sitting(Mode::Flow, &[]);
    assert!(!engine.mode_shown().network);
    let out = once(&mut engine, network());
    assert_eq!(session_box(&out), Some(true));
    let after = yes(&mut engine, &out);
    assert!(ran(&after), "{after:?}");
    finish(&mut engine, &after);
    assert!(engine.mode_shown().network);
    let next = once(&mut engine, network());
    assert!(ran(&next) && boxed(&next).is_none(), "{next:?}");
    finish(&mut engine, &next);

    engine.step(Event::Mode(Mode::Auto));
    assert!(!engine.mode_shown().network);
    let out = once(&mut engine, network());
    assert_eq!(session_box(&out), Some(false));
    assert!(!ran(&out), "{out:?}");
}

#[test]
fn a_forgotten_network_is_asked_again() {
    let mut engine = sitting(Mode::Flow, &[]);
    answered(&mut engine, network());
    engine.step(Event::Revoke { approval: 1 });
    assert!(!engine.mode_shown().network);
    let out = once(&mut engine, network());
    assert_eq!(session_box(&out), Some(true));
    assert!(!ran(&out), "{out:?}");
}

#[test]
fn a_yes_to_this_call_keeps_no_network() {
    let mut engine = sitting(Mode::Flow, &[]);
    let out = once(&mut engine, network());
    settled(&mut engine, 1, Answer::Once);
    finish(&mut engine, &out);
    assert!(!engine.mode_shown().network && engine.approvals().is_empty());
}

#[test]
fn a_files_word_on_the_network_stands_over_the_session() {
    for (word, asks) in [(Standing::Ask, true), (Standing::Off, false)] {
        let mut engine = sitting(Mode::Flow, &[(Reach::Network, word)]);
        let out = once(&mut engine, network());
        assert!(!ran(&out), "{out:?}");
        assert_eq!(session_box(&out), asks.then_some(false), "{word:?}");
    }
    let mut engine = sitting(Mode::Flow, &[(Reach::Network, Standing::Held)]);
    assert!(engine.mode_shown().network, "their file holds it");
    let out = once(&mut engine, network());
    assert!(ran(&out), "{out:?}");
}

#[test]
fn a_child_without_the_network_gets_none_from_the_sessions_yes() {
    let mut engine = sitting(Mode::Flow, &[]);
    answered(&mut engine, network());
    let child = without_network(&mut engine, AgentId::MAIN, 2, true);
    let out = judged_of(&mut engine, child, network());
    assert!(lent(&out) && !ran(&out), "{out:?}");
    assert_eq!(session_box(&out), Some(false));
}

fn commit(branch: Option<&str>, message: &str) -> Wanted {
    let mut wanted = want("commit", Kind::Commit, message);
    wanted.args = format!("{{\"message\":{message:?}}}");
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: branch.map(str::to_owned),
        fresh: None,
        parent: Some(format!("parent of {message}")),
        places: vec![writfold_core::native::commit::Place::Inside],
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

fn offered(out: &[Command]) -> Option<Option<String>> {
    boxed(out).map(|(detail, _)| detail.commit.and_then(|commit| commit.branch))
}

#[test]
fn a_commit_yes_covers_new_commits_on_the_branch_named_and_nothing_else() {
    let mut engine = sitting(Mode::Auto, &[]);
    answered(&mut engine, commit(Some("fix/x"), "one"));
    // Another parent: history was rewritten under the same branch, and
    // this is one more commit on it.
    let next = once(&mut engine, commit(Some("fix/x"), "two"));
    assert!(ran(&next) && boxed(&next).is_none(), "{next:?}");
    finish(&mut engine, &next);
    let mut fresh = commit(Some("fix/x"), "a branch made anew");
    if let Some(plan) = fresh.commit.as_mut() {
        plan.fresh = Some((true, false));
    }
    let not_it = [
        commit(Some("main"), "switched"),
        commit(Some("fix/renamed"), "renamed"),
        commit(None, "detached"),
        fresh,
    ];
    for call in not_it {
        let what = format!("{call:?}");
        let out = once(&mut engine, call);
        assert!(!ran(&out) && boxed(&out).is_some(), "{what}: {out:?}");
        let request = engine.waiting().first().map_or(0, |id| id.0);
        settled(&mut engine, request, Answer::Refuse);
    }
    // Rewriting is typed into `run`, where no branch's yes is read: it is
    // refused there, as every commit typed into `run` is.
    let amend = wanted("run", Kind::Shell, "git commit --amend", "{}");
    let out = once(&mut engine, amend);
    assert!(!ran(&out), "{out:?}");
}

#[test]
fn a_commit_yes_is_read_in_auto_and_offered_nowhere_a_file_asks() {
    let mut engine = sitting(Mode::Auto, &[]);
    answered(&mut engine, commit(Some("x"), "one"));
    engine.step(Event::Mode(Mode::Confirm));
    let out = once(&mut engine, commit(Some("x"), "two"));
    assert_eq!(offered(&out), Some(None), "{out:?}");
    assert!(!ran(&out), "{out:?}");

    let mut engine = sitting(Mode::Auto, &[(Reach::Commit, Standing::Ask)]);
    let out = once(&mut engine, commit(Some("x"), "one"));
    assert_eq!(offered(&out), Some(None), "{out:?}");
    // A yes for the session to it, however sent, keeps nothing.
    let after = yes(&mut engine, &out);
    finish(&mut engine, &after);
    assert!(engine.approvals().is_empty(), "{:?}", engine.approvals());
}
