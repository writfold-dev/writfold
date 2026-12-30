//! One row for one thing that happened, and each block ends with a word
//! (#985): the answered box, the stopped child, mail from the picker, the
//! checkpoint and the clock.
use std::path::PathBuf;
use writfold_harness::{
    bus::Sender,
    did::Did,
    engine::STOPPED_READ,
    event::{Answer, Closure, View},
    id::{AgentId, CallId, RequestId},
    tool::Status,
};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    layout::{self},
    scene::Scene,
    working::Turn,
};

const MAIN: AgentId = AgentId::MAIN;

fn asked(scene: &mut Scene, n: u64, subject: &str) {
    scene.apply(&View::Asked {
        request: RequestId(n),
        agent: MAIN,
        call: CallId(n),
        place: 0,
        tool: "run".into(),
        subject: subject.into(),
        argv: None,
        question: None,
        detail: Box::default(),
    });
}

fn closed(scene: &mut Scene, n: u64, answer: Answer, words: Option<&str>) {
    scene.apply(&View::Closed {
        request: RequestId(n),
        how: Closure::Answered,
        answer: Some((answer, words.map(str::to_owned))),
    });
}

fn call(scene: &mut Scene, n: u64, tool: &str, subject: &str) {
    scene.apply(&View::CallStarted {
        agent: MAIN,
        call: CallId(n),
        tool: tool.into(),
        subject: subject.into(),
    });
}

fn finished(scene: &mut Scene, n: u64, status: Status, trailer: &str, did: &[Did]) {
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        call: CallId(n),
        status,
        trailer: trailer.into(),
        did: did.to_vec(),
    });
}

fn answered_boxes() -> Scene {
    let mut scene = Scene::default();
    for (n, subject, answer) in [
        (1, "cargo publish", Answer::Once),
        (2, "docker compose up", Answer::Session),
    ] {
        asked(&mut scene, n, subject);
        closed(&mut scene, n, answer, None);
        call(&mut scene, n, "run", subject);
        let trailer = "# coverage=complete source=none record=ledger:s-1#31";
        finished(&mut scene, n, Status::Ok, trailer, &[Did::Exit(Some(0))]);
    }
    for (n, words) in [(3, None), (4, Some("use the other branch"))] {
        asked(&mut scene, n, "git push origin main");
        closed(&mut scene, n, Answer::Refuse, words);
        scene.apply(&View::Refused {
            agent: MAIN,
            call: Some(CallId(n)),
            site: writfold_harness::site::Site::PreTool,
            reason: "the operator refused it".into(),
            fix: Some("ask the operator for another way".into()),
            head: Some(("run".into(), "git push origin main".into())),
            parts: None,
        });
    }
    scene
}

fn stopped_children() -> Scene {
    let mut scene = Scene::default();
    call(&mut scene, 1, "spawn", "tester");
    let trailer = "# coverage=unknown source=agent:3 record=ledger:s-1#114";
    finished(&mut scene, 1, Status::Error, trailer, &[Did::Stopped]);
    call(&mut scene, 2, "spawn", "reviewer");
    finished(&mut scene, 2, Status::Error, STOPPED_READ, &[]);
    scene
}

fn picker_mail() -> Scene {
    let mut scene = Scene::default();
    let child = AgentId(1);
    scene.apply(&View::AgentAdded {
        agent: child,
        parent: Some(MAIN),
        name: "tester".into(),
    });
    scene.apply(&View::MailQueued {
        from: Sender::Operator,
        to: child,
        text: "also cover the timeout of zero and the negative one, then report".into(),
    });
    scene
}

fn checkpoint() -> Scene {
    let mut scene = Scene::default();
    call(
        &mut scene,
        1,
        "kb",
        "checkpoint --run r --note \"parser done\"",
    );
    scene.apply(&View::CallOutput {
        call: CallId(1),
        chunk: "note: parser done, tests next\n".into(),
    });
    let trailer = "# coverage=complete source=none record=ledger:s-1#12";
    finished(&mut scene, 1, Status::Ok, trailer, &[]);
    scene
}

/// A turn of 13m 51s of which a box waited 4m 49s.
fn waited() -> Scene {
    let mut scene = Scene::default();
    let mut turn = Turn::began(&scene, 0, 0);
    asked(&mut scene, 1, "make");
    turn.follow(&scene, 60_000);
    turn.follow(&scene, 200_000);
    closed(&mut scene, 1, Answer::Once, None);
    turn.follow(&scene, 349_000);
    let words = turn.closed(&scene, 831_000);
    scene.note(&words);
    scene
}

fn frame(got: &mut String, name: &str, scene: &Scene, widths: &[usize]) {
    for &width in widths {
        let room = Room {
            draw: Draw::Full,
            width,
            measure: |c| usize::from(!c.is_control()),
        };
        got.push_str(&format!("######## {name} {width}\n"));
        for line in scene
            .blocks
            .iter()
            .flat_map(|block| layout::lines(block, room))
        {
            got.push_str(line.text.trim_end());
            got.push('\n');
        }
    }
}

#[test]
fn the_transcript_rows_match_their_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut got = String::new();
    frame(&mut got, "answered", &answered_boxes(), &[80, 60]);
    frame(&mut got, "stopped", &stopped_children(), &[80, 60]);
    frame(&mut got, "mail", &picker_mail(), &[80, 60]);
    frame(&mut got, "checkpoint", &checkpoint(), &[80]);
    frame(&mut got, "waited", &waited(), &[80]);
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_status/transcript.txt");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&file, &got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got);
    Ok(())
}

#[test]
fn multiline_operator_mail_shows_all_lines_in_opened_child_transcript() {
    let mut scene = Scene::default();
    let child = AgentId(1);
    scene.apply(&View::AgentAdded {
        agent: MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::AgentAdded {
        agent: child,
        parent: Some(MAIN),
        name: "reviewer".into(),
    });
    scene.apply(&View::MailQueued {
        from: Sender::Operator,
        to: child,
        text: "path: tests/data/torn.idx\nerr: bad header\nrun index::rebuild".into(),
    });
    let room = Room {
        draw: Draw::Full,
        width: 80,
        measure: |c| usize::from(!c.is_control()),
    };
    let rows = writfold_harness_view::transcript::transcript(&scene, room, Some(child));
    let rendered: Vec<&str> = rows.iter().map(|l| l.text.trim_end()).collect();
    for wanted in [
        "path: tests/data/torn.idx",
        "err: bad header",
        "run index::rebuild",
    ] {
        assert!(
            rendered.iter().any(|r| r.contains(wanted)),
            "missing {wanted:?} in {rendered:?}"
        );
    }
    // Status line for Held::Mail upgrades alt+enter to shift+enter when kitty is active.
    let fields = writfold_harness_view::status::Fields {
        shift_enter: true,
        ..Default::default()
    };
    let bar = writfold_harness_view::status::lines(
        &fields,
        writfold_harness_view::status::Held::Mail,
        None,
        room,
        40,
    );
    assert!(
        bar.last()
            .is_some_and(|l| l.text.contains("shift+enter a new line")),
        "{bar:?}"
    );
}
