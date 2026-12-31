//! Work folders (#1293) through the engine: the box that makes one, what it
//! covers after, what a rewind leaves, and what a project or a child can
//! never do.
use super::batch::{ok, started, waits, want};
use super::children::{pass, spawned};
use crate::engine::Engine;
use crate::event::{
    Answer, Command, Event, PlannedCommit, Shown, View, Wanted, WorkAsk, WorkBy, WorkPlace,
};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::Verdict;
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::{approval::Standing, commit::Place};

const MAIN: AgentId = AgentId::MAIN;
const FOLDER: &str = "/w/b-topic";

const FREE: WorkPlace = WorkPlace {
    holds_home: false,
    holds_tree: false,
    sign_in: false,
    tool_root: false,
    reserved: false,
    unlooked: false,
};

fn shown(write: bool, place: WorkPlace) -> Shown {
    Shown {
        path: FOLDER.into(),
        write,
        signin: false,
        place,
        repos: 0,
        own: false,
    }
}

fn engine() -> Engine {
    started().with_standings(Standings::default().says(&[
        (Reach::Folders, Standing::Ask),
        (Reach::Commit, Standing::Held),
    ]))
}

/// A `run` that asks to write the folder.
fn build(n: usize, place: WorkPlace) -> Wanted {
    let args = format!(r#"{{"write":["{FOLDER}"],"why":"build"}}"#);
    let mut wanted = want("run", Kind::Shell, &format!("make -C {FOLDER} t{n}"));
    wanted.args = args;
    wanted.shows = vec![shown(true, place)];
    wanted
}

fn commit() -> Wanted {
    let mut wanted = want("commit", Kind::Commit, "Say two");
    wanted.commit = Some(Box::new(PlannedCommit {
        folder: Some(FOLDER.into()),
        branch: Some("fix/x".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: vec![Place::Inside],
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

/// Ask for one call and pass every site it waits on.
fn judged(engine: &mut Engine, wanted: Wanted) -> Vec<Command> {
    let mut out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted],
    });
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    out
}

fn boxed(out: &[Command]) -> Option<&crate::detail::Detail> {
    out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, .. }) => Some(&**detail),
        _ => None,
    })
}

fn finish(engine: &mut Engine, out: &[Command]) {
    for command in out {
        let Command::Dispatch { permit } = command else {
            continue;
        };
        let back = engine.step(Event::ToolReturned {
            call: permit.call().id,
            outcome: ok("done"),
        });
        for (agent, site, consult, call) in waits(&back) {
            engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            });
        }
    }
}

/// The call ran with no box.
fn unasked(engine: &mut Engine, wanted: Wanted) -> bool {
    let out = judged(engine, wanted);
    let ran = out
        .iter()
        .any(|command| matches!(command, Command::Dispatch { .. }));
    let asked = boxed(&out).is_some();
    finish(engine, &out);
    ran && !asked
}

/// Answer the box in front with a yes, with or without "work in this folder".
fn yes(engine: &mut Engine, folders: bool) -> Vec<Command> {
    let request = engine
        .asks
        .first()
        .map_or(RequestId(0), |open| open.request);
    let digest = (engine.asks.first())
        .map(|open| engine.digest.of(&open.call))
        .unwrap_or_default();
    engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Once,
        words: 0,
        said: None,
        folders,
        digest,
    })
}

fn told(out: &[Command]) -> bool {
    out.iter()
        .any(|command| matches!(command, Command::Work(folders) if folders == &[FOLDER]))
}

#[test]
fn one_yes_in_the_box_covers_edit_build_and_commit_and_a_rewind_keeps_it() {
    let mut engine = engine();
    let out = judged(&mut engine, build(0, FREE));
    let offered = boxed(&out).map(|detail| detail.work.clone());
    assert_eq!(offered, Some(vec![FOLDER.to_owned()]), "{out:?}");
    let ran = yes(&mut engine, true);
    assert!(told(&ran), "{ran:?}");
    finish(&mut engine, &ran);
    assert_eq!(engine.work_folders(), [FOLDER]);
    let edit = want("edit", Kind::Write, &format!("{FOLDER}/a"));
    assert!(unasked(&mut engine, edit), "edit");
    assert!(unasked(&mut engine, build(1, FREE)), "build");
    assert!(unasked(&mut engine, commit()), "commit");
    engine.step(Event::Interrupt { agent: MAIN });
    let back = engine.step(Event::Rewind {
        agent: MAIN,
        keep: 0,
    });
    assert!(boxed(&back).is_none(), "{back:?}");
    assert_eq!(engine.work_folders(), [FOLDER]);
}

#[test]
fn a_yes_once_adds_no_folder_and_the_next_write_asks_again() {
    let mut engine = engine();
    judged(&mut engine, build(0, FREE));
    let ran = yes(&mut engine, false);
    finish(&mut engine, &ran);
    assert!(engine.work_folders().is_empty(), "{ran:?}");
    let next = judged(&mut engine, build(1, FREE));
    assert!(boxed(&next).is_some(), "{next:?}");
}

#[test]
fn a_dropped_folder_is_asked_for_again() {
    let mut engine = engine();
    let add = |by| {
        Event::Work(WorkAsk::Add {
            path: FOLDER.into(),
            place: FREE,
            by,
        })
    };
    assert!(told(&engine.step(add(WorkBy::Flag))));
    assert!(unasked(&mut engine, build(0, FREE)));
    engine.step(Event::Work(WorkAsk::Drop { id: 1 }));
    assert!(engine.work_folders().is_empty());
    let next = judged(&mut engine, build(1, FREE));
    assert!(boxed(&next).is_some(), "{next:?}");
}

#[test]
fn no_project_file_and_no_model_call_adds_one_and_no_refused_place_is_one() {
    let mut engine = engine();
    let add = |by, place| {
        Event::Work(WorkAsk::Add {
            path: FOLDER.into(),
            place,
            by,
        })
    };
    for by in [WorkBy::Project, WorkBy::Call] {
        engine.step(add(by, FREE));
    }
    for place in [
        WorkPlace {
            holds_home: true,
            ..FREE
        },
        WorkPlace {
            holds_tree: true,
            ..FREE
        },
        WorkPlace {
            sign_in: true,
            ..FREE
        },
        WorkPlace {
            tool_root: true,
            ..FREE
        },
        WorkPlace {
            reserved: true,
            ..FREE
        },
        WorkPlace {
            unlooked: true,
            ..FREE
        },
    ] {
        for by in [WorkBy::Flag, WorkBy::Typed] {
            engine.step(add(by, place));
        }
        let out = judged(&mut engine, build(0, place));
        let offered = boxed(&out).map(|detail| detail.work.clone());
        assert_eq!(offered, Some(Vec::new()), "{place:?}");
        let ran = yes(&mut engine, true);
        finish(&mut engine, &ran);
    }
    assert!(engine.work_folders().is_empty());
}

/// A child without write gets none in a work folder, by `edit`, by
/// `run {"write": true}` or by naming the folder.
#[test]
fn a_child_without_write_gets_none_in_a_work_folder() {
    let mut engine = engine();
    engine.step(Event::Work(WorkAsk::Add {
        path: FOLDER.into(),
        place: FREE,
        by: WorkBy::Flag,
    }));
    if let Some(state) = engine.agents.get_mut(&MAIN) {
        state.drop_act(writfold_core::native::authority::Act::Write);
    }
    let child = spawned(&mut engine, MAIN, CallId(1));
    let edit = want("edit", Kind::Write, &format!("{FOLDER}/a"));
    let mut flag = want("run", Kind::Shell, "touch a");
    flag.args = r#"{"write":true,"why":"build"}"#.into();
    for wanted in [edit, flag, build(1, FREE)] {
        let what = format!("{} {}", wanted.tool, wanted.args);
        let mut out = engine.step(Event::ModelCalls {
            agent: child,
            calls: vec![wanted],
        });
        for (agent, site, wait, call) in waits(&out) {
            out.extend(engine.step(pass(agent, site, wait, call)));
        }
        assert!(boxed(&out).is_none(), "{what}: {out:?}");
        for command in &out {
            if let Command::Dispatch { permit } = command {
                assert!(!permit.allowed().may_write, "{what}");
                assert!(!permit.allowed().answered, "{what}");
                assert!(permit.call().kind == Kind::Shell, "{what}");
            }
        }
        finish(&mut engine, &out);
    }
}
