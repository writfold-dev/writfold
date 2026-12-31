//! The `worktree` tool (#1294) through the engine: one question each time,
//! a work folder by its yes, and nothing without it.
use super::batch::{ok, started, waits, want};
use super::children::{pass, spawned};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, NewTree, PlannedCommit, View, Wanted, WorkPlace};
use crate::id::{AgentId, CallId, RequestId};
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use writfold_core::native::approval::{Mode, Standing};

const MAIN: AgentId = AgentId::MAIN;
const MADE: &str = "/w/repo-topic";

const FREE: WorkPlace = WorkPlace {
    holds_home: false,
    holds_tree: false,
    sign_in: false,
    tool_root: false,
    reserved: false,
    unlooked: false,
};

fn engine(folders: Standing) -> Engine {
    started().with_standings(
        Standings::default().says(&[(Reach::Folders, folders), (Reach::Commit, Standing::Held)]),
    )
}

/// As [`engine`], with one reach, the folders or the changes, as given.
fn engine_with(reach: Reach, standing: Standing) -> Engine {
    let other = match reach {
        Reach::Folders => Reach::Change,
        _ => Reach::Folders,
    };
    let said = [
        (reach, standing),
        (other, Standing::Ask),
        (Reach::Commit, Standing::Held),
    ];
    started().with_standings(Standings::default().says(&said))
}

fn planned(place: WorkPlace, barred: Option<&str>) -> Wanted {
    let mut wanted = want("worktree", Kind::Worktree, "../repo-topic");
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("topic".into()),
        fresh: None,
        parent: Some("4f2a91c0ffff".into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: vec!["post-checkout".into()],
        barred: barred.map(str::to_owned),
        made: Some(NewTree {
            repository: "/w/repo".into(),
            path: MADE.into(),
            base: "HEAD".into(),
            place,
        }),
        push: None,
        forward: None,
        proposal: None,
    }));
    wanted
}

fn judged(engine: &mut Engine, agent: AgentId, wanted: Wanted) -> Vec<Command> {
    let mut out = engine.step(Event::ModelCalls {
        agent,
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

/// The dispatched call returns; what the engine then commands.
fn returns(engine: &mut Engine, out: &[Command]) -> Vec<Command> {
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
    back
}

fn dispatched(out: &[Command]) -> bool {
    (out.iter()).any(|command| matches!(command, Command::Dispatch { .. }))
}

#[test]
fn one_yes_makes_the_worktree_and_a_work_folder() {
    let mut engine = engine(Standing::Ask);
    let out = judged(&mut engine, MAIN, planned(FREE, None));
    assert!(!dispatched(&out), "nothing runs before the answer");
    let detail = boxed(&out).map(|(_, detail)| detail).unwrap_or_default();
    let folders = "a folder outside the work tree: your settings say it asks";
    assert_eq!(detail.asks, [folders]);
    let facts = detail.commit.unwrap_or_default();
    assert_eq!(facts.branch, None, "no answer for the session");
    assert!(detail.work.is_empty() && detail.offered.is_empty());
    for (name, value) in [
        ("repository", "/w/repo"),
        ("branch", "topic, new"),
        ("base", "HEAD · 4f2a91c"),
        ("path", MADE),
        ("hooks", "not run: post-checkout"),
    ] {
        assert!(
            facts.rows.contains(&(name, value.to_owned())),
            "{name}: {:?}",
            facts.rows
        );
    }
    let ran = answered(&mut engine, &out, Answer::Once);
    assert!(dispatched(&ran));
    assert!(engine.work_folders().is_empty(), "not before it is made");
    let back = returns(&mut engine, &ran);
    assert_eq!(engine.work_folders(), [MADE]);
    assert!(
        back.iter()
            .any(|command| matches!(command, Command::Work(folders) if folders == &[MADE]))
    );
    // Every worktree is asked, the next one too.
    let again = judged(&mut engine, MAIN, planned(FREE, None));
    assert!(boxed(&again).is_some());
}

#[test]
fn open_asks_nothing_and_still_makes_the_work_folder() {
    let mut engine = engine(Standing::Held);
    engine.step(Event::AllowOpen { keep: false });
    engine.step(Event::Mode(Mode::Open));
    assert_eq!(engine.mode(), Mode::Open);
    let out = judged(&mut engine, MAIN, planned(FREE, None));
    assert!(boxed(&out).is_none(), "{out:?}");
    assert!(dispatched(&out), "{out:?}");
    returns(&mut engine, &out);
    assert_eq!(engine.work_folders(), [MADE]);
}

#[test]
fn a_no_makes_neither() {
    let mut engine = engine(Standing::Ask);
    let out = judged(&mut engine, MAIN, planned(FREE, None));
    let after = answered(&mut engine, &out, Answer::Refuse);
    assert!(!dispatched(&after));
    assert!(engine.work_folders().is_empty());
}

#[test]
fn what_cannot_be_is_refused_with_no_box() {
    let held = WorkPlace {
        holds_tree: true,
        ..FREE
    };
    let cases = [
        (
            planned(FREE, Some("the path ../x exists already")),
            Standing::Ask,
            "exists already",
        ),
        (
            planned(held, None),
            Standing::Ask,
            "could not be a work folder",
        ),
        (planned(FREE, None), Standing::Off, "turns off"),
        (
            want("run", Kind::Shell, "git -C . worktree add ../x"),
            Standing::Ask,
            "use the worktree tool",
        ),
    ];
    for (wanted, folders, line) in cases {
        let mut engine = engine(folders);
        let out = judged(&mut engine, MAIN, wanted);
        assert!(boxed(&out).is_none(), "{line}");
        assert!(!dispatched(&out), "{line}");
        assert!(format!("{out:?}").contains(line), "{line}: {out:?}");
    }
}

#[test]
fn a_child_without_write_makes_no_worktree() {
    let mut engine = engine(Standing::Ask);
    if let Some(state) = engine.agents.get_mut(&MAIN) {
        state.drop_act(writfold_core::native::authority::Act::Write);
    }
    let child = spawned(&mut engine, MAIN, CallId(1));
    let out = judged(&mut engine, child, planned(FREE, None));
    assert!(boxed(&out).is_none(), "{out:?}");
    assert!(!dispatched(&out), "{out:?}");
}

#[test]
fn what_is_turned_off_or_unattended_refuses_it_in_open_too() {
    for reach in [Reach::Change, Reach::Folders] {
        for mode in [Mode::Auto, Mode::Open] {
            let mut engine = engine_with(reach, Standing::Off);
            engine.step(Event::AllowOpen { keep: false });
            engine.step(Event::Mode(mode));
            let out = judged(&mut engine, MAIN, planned(FREE, None));
            assert!(boxed(&out).is_none(), "{out:?}");
            assert!(!dispatched(&out), "{reach:?} {mode:?}: {out:?}");
            assert!(format!("{out:?}").contains("turns off"), "{out:?}");
        }
    }
    let mut engine = engine(Standing::Ask).without_operator();
    let out = judged(&mut engine, MAIN, planned(FREE, None));
    assert!(boxed(&out).is_none(), "{out:?}");
    assert!(!dispatched(&out), "{out:?}");
    assert!(format!("{out:?}").contains("no operator"), "{out:?}");
}

/// Where nothing of the session's holds it at `ask`, the box says why itself
/// and names no rule.
#[test]
fn a_worktrees_box_names_nobody_who_did_not_ask() {
    let mut engine = engine(Standing::Held);
    let out = judged(&mut engine, MAIN, planned(FREE, None));
    let rows = boxed(&out).map(|(_, detail)| detail.asks);
    let said = vec!["every new worktree is asked about".to_owned()];
    assert_eq!(rows, Some(said), "{out:?}");
}
