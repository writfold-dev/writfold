//! Kept folders (#1314) through the engine.
mod statements;

use super::batch::{ok, started, waits, want};
use crate::engine::{Engine, kept_by_id};
use crate::event::{Command, Event, Setup, Shown, View, Wanted, WorkAsk, WorkPlace};
use crate::id::AgentId;
use crate::site::Verdict;
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use crate::wants::{Want, Wants};
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{Act, At};

const MAIN: AgentId = AgentId::MAIN;
const READ_DIR: &str = "/ref/docs";
const WORK_DIR: &str = "/w/other";
const TREE_A: &str = "/work/app";
const TREE_B: &str = "/work/other-app";

const FREE: WorkPlace = WorkPlace {
    holds_home: false,
    holds_tree: false,
    sign_in: false,
    tool_root: false,
    reserved: false,
    unlooked: false,
};

fn shown(path: &str, write: bool, place: WorkPlace) -> Shown {
    Shown {
        path: path.into(),
        write,
        signin: place.sign_in,
        place,
        repos: 0,
        own: false,
    }
}

pub(super) fn judged(engine: &mut Engine, wanted: Wanted) -> Vec<Command> {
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

pub(super) fn finish(engine: &mut Engine, out: &[Command]) {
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

pub(super) fn asks(out: &[Command]) -> bool {
    out.iter()
        .any(|cmd| matches!(cmd, Command::Show(View::Asked { .. })))
}

pub(super) fn runs(out: &[Command]) -> bool {
    out.iter()
        .any(|cmd| matches!(cmd, Command::Dispatch { .. }))
}

fn read_call(path: &str, place: WorkPlace) -> Wanted {
    let mut w = want("read", Kind::Read, &format!("{path}/a.txt"));
    w.shows = vec![shown(path, false, place)];
    let at = if place.sign_in {
        At::Guarded
    } else {
        At::Beyond
    };
    w.wants = Some(Ok(Box::new(Wants::must(vec![Want::new(
        Act::Read,
        at,
        Vec::new(),
    )]))));
    w
}

fn write_call(path: &str, place: WorkPlace) -> Wanted {
    let mut w = want("run", Kind::Shell, &format!("make -C {path}"));
    w.args = format!(r#"{{"write":["{path}"],"why":"build"}}"#);
    w.shows = vec![shown(path, true, place)];
    w
}

fn with_kept_pair() -> Engine {
    let mut engine =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    for (path, write) in [(READ_DIR, false), (WORK_DIR, true)] {
        engine.step(Event::Work(WorkAsk::Kept {
            tree: TREE_A.into(),
            session_tree: TREE_A.into(),
            path: path.into(),
            write,
            place: FREE,
        }));
    }
    engine
}

fn keepable_flag(out: &[Command]) -> Option<bool> {
    out.iter().find_map(|cmd| match cmd {
        Command::Show(View::Asked { detail, .. }) => Some(detail.work_meta.keepable),
        _ => None,
    })
}

#[test]
fn kept_folders_cover_read_and_work_in_the_same_tree_and_drop_reasks() {
    let mut engine = with_kept_pair();
    let r = judged(&mut engine, read_call(READ_DIR, FREE));
    assert!(runs(&r) && !asks(&r), "kept read folder should not ask");
    finish(&mut engine, &r);
    let w = judged(&mut engine, write_call(READ_DIR, FREE));
    assert!(
        asks(&w) && !runs(&w),
        "kept read folder must not cover write"
    );

    let mut eng_w = with_kept_pair();
    let w2 = judged(&mut eng_w, write_call(WORK_DIR, FREE));
    assert!(
        runs(&w2) && !asks(&w2),
        "kept work folder should cover write"
    );
    finish(&mut eng_w, &w2);

    let listed = eng_w.step(Event::Work(WorkAsk::List));
    let text = listed
        .iter()
        .filter_map(|cmd| match cmd {
            Command::Show(View::Notice { text, .. }) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains(READ_DIR) && text.contains("kept"), "{text}");
    assert!(text.contains(WORK_DIR) && text.contains("kept"), "{text}");
    assert_eq!(kept_by_id(&eng_w, 1), Some((READ_DIR.to_owned(), false)));
    assert_eq!(kept_by_id(&eng_w, 2), Some((WORK_DIR.to_owned(), true)));

    let dropped = eng_w.step(Event::Work(WorkAsk::Drop { id: 1 }));
    assert!(!dropped.is_empty());
    let r_after = judged(&mut eng_w, read_call(READ_DIR, FREE));
    assert!(asks(&r_after), "dropped kept read folder must ask again");
}

#[test]
fn kept_folders_refused_in_other_tree_absent_sitting_or_unkeepable_place() {
    let mut other =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    other.step(Event::Work(WorkAsk::Kept {
        tree: TREE_A.into(),
        session_tree: TREE_B.into(),
        path: READ_DIR.into(),
        write: false,
        place: FREE,
    }));
    assert!(asks(&judged(&mut other, read_call(READ_DIR, FREE))));

    let mut absent = Engine::new().0;
    absent.step(Event::Configure(Box::new(Setup {
        standings: Standings::default().says(&[(Reach::Folders, Standing::Ask)]),
        requests: Some(100),
        compact: None,
        own_trees: false,
        former_addresses: false,
        no_operator: true,
    })));
    absent.step(Event::Prompt {
        agent: MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    absent.step(Event::Work(WorkAsk::Kept {
        tree: TREE_A.into(),
        session_tree: TREE_A.into(),
        path: READ_DIR.into(),
        write: false,
        place: FREE,
    }));
    assert!(kept_by_id(&absent, 1).is_none());

    let mut free_eng =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    assert_eq!(
        keepable_flag(&judged(&mut free_eng, read_call(READ_DIR, FREE))),
        Some(true)
    );

    for bad in [
        WorkPlace {
            sign_in: true,
            ..FREE
        },
        WorkPlace {
            holds_home: true,
            ..FREE
        },
        WorkPlace {
            holds_tree: true,
            ..FREE
        },
        WorkPlace {
            tool_root: true,
            ..FREE
        },
    ] {
        assert_unkeepable(bad);
    }
}

fn assert_unkeepable(bad: WorkPlace) {
    let mut eng =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    eng.step(Event::Work(WorkAsk::Kept {
        tree: TREE_A.into(),
        session_tree: TREE_A.into(),
        path: WORK_DIR.into(),
        write: true,
        place: bad,
    }));
    assert!(
        kept_by_id(&eng, 1).is_none(),
        "unkeepable place was kept: {bad:?}"
    );
    let out = judged(&mut eng, write_call(WORK_DIR, bad));
    assert!(asks(&out) || !runs(&out));
    assert_ne!(
        keepable_flag(&out),
        Some(true),
        "unkeepable write offered keep: {bad:?}"
    );
    let mut eng_r =
        started().with_standings(Standings::default().says(&[(Reach::Folders, Standing::Ask)]));
    let out_r = judged(&mut eng_r, read_call(READ_DIR, bad));
    assert_ne!(
        keepable_flag(&out_r),
        Some(true),
        "unkeepable read offered keep: {bad:?}"
    );
}
