//! Engine tests for `push` (#858) and `forward` + `worktree` beside a shown
//! repository (#1313), plus contained Git `run` refusals.
use super::batch::{ok, started, waits, want};
use super::children::pass;
use crate::engine::Engine;
use crate::event::{
    Answer, Command, Event, NewTree, PlannedCommit, PlannedForward, PlannedPush, View, Wanted,
    WorkPlace,
};
use crate::id::{AgentId, RequestId};
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use writfold_core::native::approval::{Mode, Standing};

const MAIN: AgentId = AgentId::MAIN;

const FREE: WorkPlace = WorkPlace {
    holds_home: false,
    holds_tree: false,
    sign_in: false,
    tool_root: false,
    reserved: false,
    unlooked: false,
};

fn planned_push(
    remote: &str,
    branch: &str,
    tip: &str,
    branch_exists: bool,
    remote_exists: bool,
) -> Wanted {
    let mut wanted = want("push", Kind::Push, &format!("{remote}/{branch}"));
    wanted.args = format!(r#"{{"branch":"{branch}","remote":"{remote}"}}"#);
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some(branch.into()),
        fresh: None,
        parent: Some(tip.into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: vec!["pre-push".into()],
        barred: None,
        made: None,
        push: Some(PlannedPush {
            remote: remote.into(),
            url: "https://***@example.com/org/repo.git".into(),
            branch: branch.into(),
            tip: tip.into(),
            branch_exists,
            remote_exists,
            commits: vec![("1234567".into(), "Add push tool".into())],
        }),
        forward: None,
        proposal: None,
    }));
    wanted
}

fn planned_forward(folder: Option<&str>, branch: &str, from: &str, to: &str) -> Wanted {
    let mut wanted = want("forward", Kind::Forward, "main");
    wanted.args = r#"{"to":"main"}"#.into();
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: folder.map(str::to_owned),
        branch: Some(branch.into()),
        fresh: None,
        parent: Some(from.into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: vec!["post-merge".into(), "post-checkout".into()],
        barred: None,
        made: None,
        push: None,
        forward: Some(PlannedForward {
            folder: folder.unwrap_or("/w/repo").into(),
            branch: branch.into(),
            from: from.into(),
            to: to.into(),
            target: "main".into(),
            commits: vec![("bbbbbbb".into(), "Advance base".into())],
        }),
        proposal: None,
    }));
    wanted
}

fn judged(engine: &mut Engine, wanted: Wanted) -> Vec<Command> {
    let mut out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted],
    });
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(pass(agent, site, consult, call)));
    }
    out
}

fn boxed(out: &[Command]) -> Option<(RequestId, crate::detail::Detail)> {
    out.iter().find_map(|command| match command {
        Command::Show(View::Asked {
            request, detail, ..
        }) => Some((*request, (**detail).clone())),
        _ => None,
    })
}

fn answered(engine: &mut Engine, out: &[Command], answer: Answer) -> Vec<Command> {
    let Some((request, detail)) = boxed(out) else {
        return Vec::new();
    };
    let mut after = engine.step(Event::OperatorAnswer {
        request,
        answer,
        words: 0,
        said: None,
        folders: false,
        digest: detail.digest,
    });
    for (agent, site, consult, call) in waits(&after) {
        after.extend(engine.step(pass(agent, site, consult, call)));
    }
    after
}

fn finish(engine: &mut Engine, out: &[Command]) {
    let mut back = Vec::new();
    for command in out {
        if let Command::Dispatch { permit } = command {
            back.extend(engine.step(Event::ToolReturned {
                call: permit.call().id,
                outcome: ok("done"),
            }));
        }
    }
    for (agent, site, consult, call) in waits(&back) {
        engine.step(pass(agent, site, consult, call));
    }
}

fn dispatched(out: &[Command]) -> bool {
    out.iter()
        .any(|command| matches!(command, Command::Dispatch { .. }))
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn push_asks_as_publish_even_when_commit_is_held_and_moved_tip_asks_again() -> TestResult {
    let mut engine = started().with_standings(Standings::default().says(&[
        (Reach::Commit, Standing::Held),
        (Reach::Publish, Standing::Ask),
    ]));
    let out1 = judged(
        &mut engine,
        planned_push("origin", "topic", "aaaa1111", true, true),
    );
    assert!(!dispatched(&out1), "commit held never admits push");
    let (_, d1) = boxed(&out1).ok_or("push box")?;
    assert_eq!(d1.rung, "publishing");
    let facts = d1.commit.as_ref().ok_or("push facts")?;
    assert_eq!(
        facts.branch, None,
        "push never offers session branch approval"
    );
    assert!(
        facts
            .rows
            .iter()
            .any(|(k, v)| *k == "remote" && v.contains("https://***@example.com/org/repo.git")),
        "{:?}",
        facts.rows
    );
    assert!(
        facts
            .rows
            .iter()
            .any(|(k, v)| *k == "leaves" && v.contains("leaves this machine")),
        "{:?}",
        facts.rows
    );
    let ran1 = answered(&mut engine, &out1, Answer::Once);
    assert!(dispatched(&ran1));
    finish(&mut engine, &ran1);

    // Branch moved to a new tip -> digest differs -> asks again!
    let out2 = judged(
        &mut engine,
        planned_push("origin", "topic", "bbbb2222", true, true),
    );
    assert!(!dispatched(&out2), "moved tip must ask again");
    let (_, d2) = boxed(&out2).ok_or("second push box")?;
    assert_ne!(d1.digest, d2.digest, "moved tip must change digest");
    Ok(())
}

#[test]
fn push_refuses_missing_branch_or_remote_without_a_box() {
    let mut engine =
        started().with_standings(Standings::default().says(&[(Reach::Publish, Standing::Ask)]));
    let no_branch = judged(
        &mut engine,
        planned_push("origin", "missing", "", false, true),
    );
    assert!(boxed(&no_branch).is_none());
    assert!(!dispatched(&no_branch));
    assert!(format!("{no_branch:?}").contains("local branch does not exist"));

    let no_remote = judged(
        &mut engine,
        planned_push("nope", "main", "aaaa1111", true, false),
    );
    assert!(boxed(&no_remote).is_none());
    assert!(!dispatched(&no_remote));
    assert!(format!("{no_remote:?}").contains("remote is not configured"));
}

#[test]
fn contained_git_push_and_ff_commands_are_refused_before_any_box() {
    let mut engine = started().with_standings(Standings::default().says(&[
        (Reach::Publish, Standing::Ask),
        (Reach::Commit, Standing::Ask),
    ]));
    for (cmd, expected) in [
        ("git push origin main", "use the push tool"),
        ("git merge --ff-only main", "use the forward tool"),
        ("git pull --ff-only origin main", "use the forward tool"),
        ("git rebase main", "use the forward tool"),
    ] {
        let out = judged(&mut engine, want("run", Kind::Shell, cmd));
        assert!(boxed(&out).is_none(), "{cmd}: {out:?}");
        assert!(!dispatched(&out), "{cmd}: {out:?}");
        assert!(format!("{out:?}").contains(expected), "{cmd}: {out:?}");
    }
}

#[test]
fn forward_is_judged_as_commit_across_confirm_auto_and_flow() -> TestResult {
    assert_eq!(
        Reach::Commit.class(),
        writfold_core::native::approval::Class::Commit
    );
    // Confirm asks every time (no session branch offer).
    let mut confirm = started().with_standings(Standings::default());
    confirm.step(Event::Mode(Mode::Confirm));
    let out = judged(
        &mut confirm,
        planned_forward(None, "topic", "1111111", "2222222"),
    );
    let (_, detail) = boxed(&out).ok_or("confirm asks forward")?;
    assert_eq!(detail.commit.as_ref().and_then(|c| c.branch.as_ref()), None);

    // Auto asks once per branch, and session approval covers subsequent commit on same branch!
    let mut auto = started().with_standings(Standings {
        operator: crate::standings::Words::default(),
        ..Standings::default()
    });
    auto.step(Event::Mode(Mode::Auto));
    let out_fwd = judged(
        &mut auto,
        planned_forward(None, "topic", "1111111", "2222222"),
    );
    let (_, detail) = boxed(&out_fwd).ok_or("auto asks forward once")?;
    assert_eq!(
        detail.commit.as_ref().and_then(|c| c.branch.as_deref()),
        Some("topic")
    );
    let ran_fwd = answered(&mut auto, &out_fwd, Answer::Session);
    assert!(dispatched(&ran_fwd));
    finish(&mut auto, &ran_fwd);

    // Second forward on the same branch asks nothing!
    let out_fwd2 = judged(
        &mut auto,
        planned_forward(None, "topic", "2222222", "3333333"),
    );
    assert!(
        boxed(&out_fwd2).is_none(),
        "branch approval covers second forward"
    );
    assert!(dispatched(&out_fwd2));
    finish(&mut auto, &out_fwd2);

    // Flow holds forward without asking!
    let mut flow = started().with_standings(Standings {
        operator: crate::standings::Words::default(),
        ..Standings::default()
    });
    flow.step(Event::Mode(Mode::Flow));
    let out_flow = judged(
        &mut flow,
        planned_forward(None, "topic", "1111111", "2222222"),
    );
    assert!(boxed(&out_flow).is_none(), "flow holds forward");
    assert!(dispatched(&out_flow));

    // Commit turned off refuses forward too.
    let mut off =
        started().with_standings(Standings::default().says(&[(Reach::Commit, Standing::Off)]));
    let out_off = judged(
        &mut off,
        planned_forward(None, "topic", "1111111", "2222222"),
    );
    assert!(boxed(&out_off).is_none());
    assert!(!dispatched(&out_off));
    Ok(())
}

#[test]
fn worktree_refuses_when_new_path_would_cover_repository() {
    let mut engine =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    let mut bad = want("worktree", Kind::Worktree, "/w");
    bad.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("topic".into()),
        fresh: None,
        parent: Some("4f2a91c0ffff".into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: Some(NewTree {
            repository: "/w/repo".into(),
            // New folder is an ancestor of repository -> worktree_covers MUST refuse!
            path: "/w".into(),
            base: "HEAD".into(),
            place: FREE,
        }),
        push: None,
        forward: None,
        proposal: None,
    }));
    let out = judged(&mut engine, bad);
    assert!(boxed(&out).is_none(), "must refuse without a box");
    assert!(!dispatched(&out));
    assert!(engine.work_folders().is_empty());
}
