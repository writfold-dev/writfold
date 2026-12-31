//! `/status` (#850) against golden frames at 100 and 60
//! columns. `WRITFOLD_BLESS=1` rewrites them; read the diff.
use std::path::PathBuf;
use writfold_harness::{
    event::{Mode, ModeShown, ModelChoice, View},
    id::AgentId,
    standings::Standings,
};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    layout::{self},
    models::Known,
    report::{self, Place, Stands},
    scene::{Fact, Scene},
};

fn cells(_: char) -> usize {
    1
}

fn scene() -> Scene {
    let mut scene = Scene::default();
    for text in ["one", "two"] {
        scene.apply(&View::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
            places: Vec::new(),
            blocks: Vec::new(),
        });
    }
    scene
}

fn stands() -> Stands {
    Stands {
        held: Vec::new(),
        signed_in: "Using ChatGPT plan as you · see and limit its use at https://chatgpt.com/settings/usage".into(),
        turn: "300 model requests, children's included · the default".into(),
        effort_from: None,
        own: None,
        model: Some(ModelChoice {
            id: "gpt-6.3-astra".into(),
            effort: Some("high".into()),
        }),
        known: Known {
            id: "gpt-6.3-astra".into(),
            window: Some(1_050_000),
            efforts: Default::default(),
            ..Known::default()
        },
        session: "7f3a9c04".into(),
        resumed: true,
        place: Place {
            folder: "/home/u/work/harbor".into(),
            run: "fix-timeout-default".into(),
            home_cmd: None,
            ..Place::default()
        },
        step: Some((2, 4)),
        kb: "~/kb".into(),
        pin: Some("9c41e07".into()),
        rules: 3,
        modes: 1,
        sandbox: "bubblewrap · a filter on 41 system calls".into(),
        roots: 2,
        shown: Vec::new(),
        files: vec!["~/workspace/AGENTS.md".into(), "AGENTS.md@4f2a91c".into()],
        children: vec!["gpt-6-luna (low, medium)".into()],
        standings: Standings::default(),
    }
}

fn frame(got: &mut String, name: &str, (title, facts): (&str, Vec<Fact>)) {
    for width in [100, 60] {
        let room = Room {
            draw: writfold_harness_view::cells::Draw::Full,
            width,
            measure: cells,
        };
        let mut scene = Scene::default();
        scene.report(title, facts.clone());
        got.push_str(&format!("######## {name} {width}\n"));
        for line in scene
            .blocks
            .iter()
            .flat_map(|block| layout::lines(block, room))
        {
            assert!(line.text.chars().count() <= width, "{}", line.text);
            got.push_str(line.text.trim_end());
            got.push('\n');
        }
    }
}

#[test]
fn the_reports_match_their_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut got = String::new();
    let mut asked = scene();
    // What is owed is named here: the status line says only that it is.
    asked.apply(&View::Owes {
        agent: AgentId::MAIN,
        what: Some("writfold kb gate run unit --about change=fix/timeout-default".into()),
    });
    frame(&mut got, "status", report::status(&asked, &stands()));
    let mut confirm = Scene::default();
    confirm.apply(&View::Mode(ModeShown {
        mode: Mode::Confirm,
        cycle: false,
        ceiling: Mode::Open,
        open_kept: false,
        network: false,
    }));
    let bare = Stands {
        signed_in: "not signed in; type /login".into(),
        session: "s".into(),
        place: Place {
            run: "run-0".into(),
            ..Place::default()
        },
        kb: "~/kb".into(),
        sandbox: "bubblewrap".into(),
        ..Stands::default()
    };
    frame(&mut got, "new", report::status(&confirm, &bare));
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_status/reports.txt");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&file, &got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got);
    Ok(())
}

/// A report asked for while a reply is being written goes under it, and the
/// reply stays one block with its words once.
#[test]
fn a_report_does_not_split_a_reply() {
    let agent = AgentId::MAIN;
    let mut scene = Scene::default();
    let delta = |text: &str| View::Delta {
        agent,
        text: text.into(),
    };
    scene.apply(&delta("The default "));
    scene.report("status", Vec::new());
    scene.apply(&delta("is 5 ms."));
    scene.apply(&View::Text {
        agent,
        text: "The default is 5 ms.".into(),
    });
    let bodies: Vec<&str> = scene
        .blocks
        .iter()
        .map(|block| block.body.as_str())
        .collect();
    assert_eq!(bodies, ["The default is 5 ms.", ""]);
}

/// With no effort sent `/status` says which the model takes and who said
/// so, or that nobody has (#1573).
#[test]
fn status_says_where_the_models_own_effort_is_from() {
    let own = |listed| {
        let word = "medium".to_owned();
        Some(writfold_harness_view::models::Own { word, listed })
    };
    for (own, want) in [
        (
            own(false),
            "effort medium (the model's own, as a response reported)",
        ),
        (
            own(true),
            "effort medium (the model's own, from the plan's list)",
        ),
        (
            None,
            "effort default (the model's own; the provider has not said which)",
        ),
    ] {
        let mut stands = Stands { own, ..stands() };
        if let Some(model) = &mut stands.model {
            model.effort = None;
        }
        let (_, facts) = report::status(&scene(), &stands);
        assert!(format!("{facts:?}").contains(want), "{facts:?}");
    }
}
