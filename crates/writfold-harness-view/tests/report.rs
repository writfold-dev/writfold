//! `/status` and `/usage` (#850) against golden frames at 100 and 60
//! columns. `WRITFOLD_BLESS=1` rewrites them; read the diff.
use std::path::PathBuf;
use writfold_harness::{
    event::{Mode, ModelChoice, Spent, Used, View},
    id::AgentId,
    standings::Standings,
};
use writfold_harness_view::{
    layout::{self, Room},
    models::Known,
    report::{self, Meter, Plan, Stands},
    scene::{Fact, Scene},
};

fn cells(_: char) -> usize {
    1
}

fn spent(requests: u64, granted: Option<u64>, counts: [Option<u64>; 3]) -> Spent {
    let [input, cached, output] = counts;
    Spent {
        requests,
        granted,
        used: Used {
            total: input.zip(output).map(|(a, b)| a.saturating_add(b)),
            input,
            cached,
            output,
        },
    }
}

fn scene() -> Scene {
    let mut scene = Scene::default();
    let agents = [
        (
            "main",
            spent(18, None, [Some(212_400), Some(180_100), Some(9_800)]),
            Some(41_200),
        ),
        (
            "reviewer",
            spent(7, Some(20), [Some(31_000), None, Some(2_200)]),
            None,
        ),
        (
            "a-tester-with-a-name-longer-than-its-column",
            spent(2, Some(20), [Some(1_412_400), Some(1_380_100), Some(980)]),
            None,
        ),
        ("quiet", spent(2, Some(20), [None; 3]), None),
        ("waiting", Spent::default(), None),
    ];
    for (at, (name, spent, context)) in (0..).zip(agents) {
        let agent = AgentId(at);
        scene.apply(&View::AgentAdded {
            agent,
            parent: (at > 0).then_some(AgentId::MAIN),
            name: name.into(),
        });
        scene.apply(&View::Usage {
            agent,
            spent,
            context,
        });
    }
    for text in ["one", "two"] {
        scene.apply(&View::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
        });
    }
    scene
}

fn stands() -> Stands {
    Stands {
        signed_in: "Using ChatGPT plan as you · see and limit its use at https://chatgpt.com/settings/usage".into(),
        model: Some(ModelChoice {
            id: "gpt-6.3-astra".into(),
            effort: Some("high".into()),
        }),
        known: Known {
            id: "gpt-6.3-astra".into(),
            window: Some(1_050_000),
            efforts: &[],
        },
        session: "7f3a9c04".into(),
        resumed: true,
        run: "fix-timeout-default".into(),
        step: Some((2, 4)),
        kb: "~/kb".into(),
        pin: Some("9c41e07".into()),
        rules: 3,
        modes: 1,
        sandbox: "bubblewrap · a filter on 41 system calls".into(),
        roots: 2,
        files: vec!["~/workspace/AGENTS.md".into(), "AGENTS.md@4f2a91c".into()],
        standings: Standings::default(),
    }
}

fn frame(got: &mut String, name: &str, (title, facts): (&str, Vec<Fact>)) {
    for width in [100, 60] {
        let room = Room {
            draw: writfold_harness_view::markdown::Draw::Full,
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
    let asked = scene();
    let plan = |refused| {
        Some(Plan {
            page: "https://chatgpt.com/settings/usage".into(),
            refused,
        })
    };
    let words = "the limit is reached. Resets at 14:00.";
    let on_plan = Meter {
        window: Some(1_050_000),
        cut_at: 120_000,
        plan: plan(None),
    };
    let refused = Meter {
        plan: plan(Some(("main".into(), 18, words.into()))),
        ..on_plan.clone()
    };
    frame(&mut got, "usage", report::usage(&asked, &on_plan));
    frame(&mut got, "refused", report::usage(&asked, &refused));
    frame(
        &mut got,
        "no window",
        report::usage(&asked, &Meter::default()),
    );
    frame(
        &mut got,
        "nothing",
        report::usage(&Scene::default(), &on_plan),
    );
    frame(&mut got, "status", report::status(&asked, &stands()));
    let mut confirm = Scene::default();
    confirm.apply(&View::Mode(Mode::Confirm));
    let bare = Stands {
        signed_in: "not signed in; type /login".into(),
        session: "s".into(),
        run: "run-0".into(),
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
