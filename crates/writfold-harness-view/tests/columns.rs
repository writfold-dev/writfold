//! The agent rows and the Session tab's table in columns (#1130), as drawn in
//! the design's `children` frames. `WRITFOLD_BLESS=1` writes the file.
use std::path::PathBuf;
use writfold_harness::{
    children::Source,
    event::{ModelChoice, Spent, Used, View},
    id::AgentId,
    turn::Ended,
};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    rows::agent_rows,
    scene::Scene,
    tape::{ascii_cells, cells},
    usage::{self, About, Tab},
};

type Measure = fn(char) -> usize;
type Agent = (
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
);

const DRAWN: [Agent; 4] = [
    ("main", "gpt-6.3-astra", None, "waiting on 3 agents"),
    (
        "reviewer",
        "gpt-6.2-sol",
        Some("high"),
        "Read(src/config.rs)",
    ),
    ("scout", "kimi/k3.2-flash", None, "Search(timeout_ms)"),
    ("docs", "zai/glm-5.4", Some("max"), "writing"),
];

fn scene(agents: &[Agent]) -> Scene {
    let mut scene = Scene::default();
    for (at, (name, model, effort, words)) in agents.iter().enumerate() {
        let agent = AgentId(u32::try_from(at).unwrap_or(0));
        scene.apply(&View::AgentAdded {
            agent,
            parent: (at > 0).then_some(AgentId::MAIN),
            name: (*name).to_owned(),
        });
        scene.apply(&View::AgentModel {
            agent,
            choice: ModelChoice {
                id: (*model).to_owned(),
                effort: effort.map(str::to_owned),
            },
            source: Source::Spawn,
        });
        scene.apply(&View::AgentStatus {
            agent,
            status: (*words).to_owned(),
        });
        scene.apply(&View::Usage {
            agent,
            spent: Spent {
                requests: 3,
                answered: 3,
                failed: 0,
                granted: (at > 0).then_some(20),
                used: Used::of(3_200),
            },
            context: None,
        });
    }
    scene
}

fn frames() -> String {
    let mut ended = scene(&DRAWN);
    ended.apply(&View::TurnEnded {
        agent: AgentId(3),
        how: Ended::Settled,
    });
    let about = About {
        provider: "OpenAI",
        model: Some("gpt-6.3-astra".into()),
        window: Some(1_050_000),
        cut_at: 0,
        sign_in: None,
        codex: None,
        refused: None,
        unrecorded: None,
        record: Default::default(),
        cells: Default::default(),
        now: 0,
        zone: 0,
        key_page: None,
        providers: Vec::new(),
        today_providers: Vec::new(),
    };
    let mut out = String::new();
    let measures: [(&str, Measure); 2] = [("", cells), (" ascii", ascii_cells)];
    for (how, measure) in measures {
        for width in [100, 80, 60] {
            let room = Room {
                width,
                measure,
                draw: Draw::Full,
            };
            out.push_str(&format!("######## {width}{how}\n"));
            let scenes = [scene(&DRAWN), ended.clone(), scene(&DRAWN[..1])];
            for scene in &scenes {
                scene.measure_anew();
                for line in agent_rows(scene, room, None) {
                    out.push_str(line.text.trim_end());
                    out.push('\n');
                }
                out.push_str("--\n");
            }
            let table = usage::body(Tab::Session, &scene(&DRAWN), &about, room);
            for line in (table.iter())
                .skip_while(|line| {
                    !line.text.contains("requests") && !line.text.contains("answered")
                })
                .take(7)
            {
                out.push_str(line.text.trim_end());
                out.push('\n');
            }
        }
    }
    out
}

#[test]
fn the_columns_match_their_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_columns.txt");
    let got = frames();
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&file, &got)?;
    }
    let wanted = std::fs::read_to_string(&file)?;
    assert_eq!(wanted, got);
    Ok(())
}
