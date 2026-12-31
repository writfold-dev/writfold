//! A session answer for read-only folders (#981), seen through the engine:
//! what it covers, what it never does, and that it outlives a resume.
use super::super::batch::{started, waits};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Shown, View, Wanted};
use crate::id::{AgentId, RequestId};
use crate::site::Verdict;
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::approval::Standing;

const MAIN: AgentId = AgentId::MAIN;

fn asking() -> Engine {
    started().with_standings(Standings::default().says(&[
        (Reach::Network, Standing::Ask),
        (Reach::Folders, Standing::Ask),
    ]))
}

fn read(path: &str) -> Shown {
    Shown {
        path: path.into(),
        write: false,
        signin: false,
        place: crate::event::WorkPlace {
            holds_home: false,
            holds_tree: false,
            sign_in: false,
            tool_root: false,
            reserved: false,
            unlooked: false,
        },
        repos: 0,
        own: false,
    }
}

fn run(command: &str, args: &str, shows: &[Shown]) -> Wanted {
    Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: shows.to_vec(),
        commit: None,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: command.into(),
        args: args.into(),
    }
}

const BOTH: &str = r#"{"read":["~/.cargo/bin","~/.rustup"],"why":"build"}"#;

fn toolchain() -> [Shown; 2] {
    [read("/h/.cargo/bin"), read("/h/.rustup")]
}

fn compound(n: usize) -> Wanted {
    run(&format!("X={n}; cargo test && echo $X"), BOTH, &toolchain())
}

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

fn detail(out: &[Command]) -> Option<&crate::detail::Detail> {
    out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, .. }) => Some(&**detail),
        _ => None,
    })
}

/// What the box of a call that asked shows; nothing when none was raised.
fn box_of(out: &[Command]) -> crate::detail::Detail {
    detail(out).cloned().unwrap_or_default()
}

fn ran(out: &[Command]) -> bool {
    out.iter()
        .any(|command| matches!(command, Command::Dispatch { .. }))
}

fn answered(engine: &mut Engine, folders: bool) -> Vec<Command> {
    let open = engine.asks.first().map(|open| open.request);
    let request = open.unwrap_or(RequestId(0));
    let digest = (engine.asks.first())
        .map(|open| engine.digest.of(&open.call))
        .unwrap_or_default();
    engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Once,
        words: 2,
        said: None,
        folders,
        digest,
    })
}

/// Run `wanted`, answering nothing, and end its turn's call so the next one
/// can be asked for.
fn covered(engine: &mut Engine, wanted: Wanted) -> bool {
    let out = judged(engine, wanted);
    ran(&out) && detail(&out).is_none()
}

fn fresh(mut engine: Engine) -> Engine {
    engine.step(Event::Interrupt { agent: MAIN });
    let prompt = engine.step(Event::Prompt {
        agent: MAIN,
        text: "go on".into(),
        blocks: Vec::new(),
    });
    for (agent, site, consult, call) in waits(&prompt) {
        engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        });
    }
    engine
}

/// The first call is answered for the session.
fn kept() -> Engine {
    let mut engine = asking();
    judged(&mut engine, compound(0));
    answered(&mut engine, true);
    fresh(engine)
}

#[test]
fn one_session_answer_covers_every_later_command_that_needs_those_folders() {
    let mut engine = asking();
    let out = judged(&mut engine, compound(0));
    let shown = box_of(&out);
    assert_eq!(shown.offered, ["/h/.cargo/bin", "/h/.rustup"]);
    assert_eq!(shown.read, shown.offered);
    assert!(shown.asks[0].contains("your settings"), "{shown:?}");
    assert!(ran(&answered(&mut engine, true)));
    let mut engine = fresh(engine);
    for n in 1..=5 {
        assert!(covered(&mut engine, compound(n)), "command {n} asked");
        engine = fresh(engine);
    }
    let under = run("ls", BOTH, &[read("/h/.rustup/toolchains")]);
    assert!(covered(&mut engine, under));
}

#[test]
fn a_sibling_a_write_and_a_sign_in_are_still_asked() {
    let write = Shown {
        write: true,
        ..read("/h/.rustup")
    };
    let signin = Shown {
        signin: true,
        ..read("/h/.rustup/x")
    };
    for (shows, once) in [
        (read("/h/.rustup-other"), None),
        (write, Some("work")),
        (signin, Some("sign-in")),
    ] {
        let mut engine = kept();
        let out = judged(&mut engine, run("ls", BOTH, std::slice::from_ref(&shows)));
        let shown = box_of(&out);
        assert!(detail(&out).is_some(), "it asks");
        match once {
            None => assert_eq!(shown.offered, [shows.path]),
            // A folder to write is offered as a work folder (#1293).
            Some("work") => {
                assert!(shown.offered.is_empty(), "{shown:?}");
                assert_eq!(shown.work, [shows.path]);
            }
            Some(word) => {
                assert!(shown.offered.is_empty(), "{shown:?}");
                assert!(shown.once.iter().any(|row| row.contains(word)), "{shown:?}");
            }
        }
    }
}

#[test]
fn approved_folders_and_the_network_ask_for_the_network_only() {
    let mut engine = kept();
    let args = r#"{"read":["~/.rustup"],"network":true,"why":"fetch"}"#;
    let wanted = run("cargo fetch; true", args, &toolchain()[1..]);
    let out = judged(&mut engine, wanted);
    let shown = box_of(&out);
    assert_eq!(shown.rung, "the network");
    assert_eq!(shown.shown, ["/h/.rustup"]);
    assert!(
        shown.offered.is_empty() && shown.read.is_empty(),
        "{shown:?}"
    );
    assert!(
        shown.once.iter().any(|row| row.contains("shell")),
        "{shown:?}"
    );
}

#[test]
fn words_approved_for_the_network_never_stand_for_folders() {
    let mut engine = asking();
    let args = r#"{"network":true,"why":"x"}"#;
    judged(&mut engine, run("cargo fetch", args, &[]));
    let digest = engine.digest.of(&engine.asks[0].call);
    engine.step(Event::OperatorAnswer {
        request: engine.asks[0].request,
        answer: Answer::Session,
        words: 2,
        said: None,
        folders: false,
        digest,
    });
    let mut engine = fresh(engine);
    let both = r#"{"network":true,"read":["~/.rustup"],"why":"x"}"#;
    let out = judged(&mut engine, run("cargo fetch", both, &toolchain()[1..]));
    assert!(!ran(&out) && detail(&out).is_some(), "{out:?}");
}

#[test]
fn a_resume_keeps_the_folders_and_forget_drops_them() {
    let mut engine = kept();
    engine.step(Event::Resumed);
    assert_eq!(engine.kept_folders(), ["/h/.cargo/bin", "/h/.rustup"]);
    assert!(covered(&mut engine, compound(1)));
    let mut engine = fresh(engine);
    let id = engine
        .granted()
        .iter()
        .find(|held| !held.once)
        .map(|held| held.id);
    engine.step(Event::Revoke {
        approval: id.unwrap_or(0),
    });
    assert!(engine.kept_folders().is_empty());
    let out = judged(&mut engine, compound(2));
    assert!(detail(&out).is_some() && !ran(&out), "{out:?}");
}

#[test]
fn a_refusal_keeps_nothing_and_the_digest_names_the_folders() {
    let mut engine = asking();
    judged(&mut engine, compound(0));
    let request = engine.asks[0].request;
    let digest = engine.digest.of(&engine.asks[0].call);
    let mut moved = engine.asks[0].call.clone();
    moved.shows[1].path = "/h/elsewhere".into();
    assert_ne!(engine.digest.of(&moved), digest);
    engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Refuse,
        words: 2,
        said: None,
        folders: true,
        digest,
    });
    assert!(engine.kept_folders().is_empty());
}

/// With no operator no session approval counts, whatever the session holds
/// (#1072): the call is refused, not run.
#[test]
fn with_no_operator_a_kept_folder_covers_nothing() {
    let engine = kept();
    let mut engine = engine.without_operator();
    let out = judged(&mut engine, compound(1));
    assert!(!ran(&out), "{out:?}");
    assert!(detail(&out).is_none(), "and nothing is asked: {out:?}");
}
