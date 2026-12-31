//! The rows over many rosters and widths: the numbers are whole, they stand
//! in columns, and nothing is wider than the terminal.
use super::{
    columns::{COUNTED, Held},
    *,
};
use crate::cells::cells;
use writfold_harness::{
    children::Source,
    event::{ModelChoice, Spent, Used, View},
};

mod gap;

const MAIN: AgentId = AgentId::MAIN;

fn one(_: char) -> usize {
    1
}

fn room(width: usize, measure: fn(char) -> usize) -> Room {
    Room {
        draw: crate::cells::Draw::Full,
        width,
        measure,
    }
}

/// A few numbers from a seed: the same for the same seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

fn usage(agent: AgentId, requests: u64, granted: Option<u64>, total: u64) -> View {
    View::Usage {
        agent,
        spent: Spent {
            requests,
            answered: requests,
            failed: 0,
            granted,
            used: Used::of(total),
        },
        context: None,
    }
}

/// A scene with one to six children, some nested, some ended, with every
/// kind of count and words.
fn scene(seed: u64) -> Scene {
    let mut dice = Dice(seed);
    let mut scene = Scene::default();
    let add = |agent, parent, name: &str| View::AgentAdded {
        agent,
        parent,
        name: name.to_owned(),
    };
    scene.apply(&add(MAIN, None, "main"));
    scene.apply(&View::Prompt {
        agent: MAIN,
        text: "go".to_owned(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene.clock(0);
    let children = 1 + u32::try_from(dice.roll(6)).unwrap_or(0);
    for n in 1..=children {
        let agent = AgentId(n);
        let parent = if n > 1 && dice.roll(3) == 0 {
            AgentId(n - 1)
        } else {
            MAIN
        };
        let names = ["tester", "reviewer", "a-rather-long-name", "x"];
        let name = names[usize::try_from(dice.roll(4)).unwrap_or(0)];
        scene.apply(&add(agent, Some(parent), name));
        scene.clock(dice.roll(4_000_000));
        let words = ["thinking", "Run(cargo test -p harbor timeout)", "writing"];
        scene.apply(&View::AgentStatus {
            agent,
            status: words[usize::try_from(dice.roll(3)).unwrap_or(0)].to_owned(),
        });
        if dice.roll(4) > 0 {
            let total = [7, 980, 12_400, 212_400, 1_200_000];
            let total = total[usize::try_from(dice.roll(5)).unwrap_or(0)];
            scene.apply(&usage(agent, dice.roll(40), Some(40), total));
        }
        if dice.roll(3) == 0 {
            scene.apply(&View::TurnEnded {
                agent,
                how: Ended::Interrupted,
            });
        }
        if dice.roll(3) == 0
            && let Some(row) = scene.agents.last_mut()
        {
            row.mail = u32::try_from(1 + dice.roll(12)).unwrap_or(1);
        }
    }
    scene.apply(&usage(MAIN, 3, None, 19_400));
    scene.clock(4_000_000 + dice.roll(9_000_000));
    scene
}

/// Where `text` ends on a row, in characters, searched from the right.
fn ends(row: &str, text: &str) -> Option<usize> {
    let at = row.rfind(text)?;
    Some(row[..at].chars().count() + text.chars().count())
}

#[test]
fn the_time_and_the_tokens_are_whole_on_every_row_and_in_one_column() {
    for seed in 0..300 {
        let scene = scene(seed);
        for width in 40..=160 {
            let (lines, hits) = agent_rows_with(&scene, room(width, one), None);
            let (mut times, mut tokens) = (Vec::new(), Vec::new());
            for (line, hit) in lines.iter().zip(&hits) {
                let Some(row) = hit.and_then(|id| scene.agents.iter().find(|r| r.agent == id))
                else {
                    continue;
                };
                let (time, used) = spent(&scene, row);
                let time = time.unwrap_or_default();
                let at = ends(&line.text, &time);
                assert!(at.is_some(), "{seed} {width}: no {time} in {:?}", line.text);
                times.push(at.unwrap_or(0));
                if let Some(used) = used {
                    let count = bare(&used);
                    assert!(
                        line.text.trim_end_matches(" tokens").ends_with(count),
                        "{seed} {width}: no {count} in {:?}",
                        line.text
                    );
                    tokens.push(line.text.chars().count());
                }
                if let Some(granted) = row.spent.granted.filter(|_| width >= COUNTED) {
                    let count = format!("{}/{granted}", row.spent.requests);
                    assert!(
                        line.text.contains(&count),
                        "{seed} {width}: {:?}",
                        line.text
                    );
                }
            }
            for column in [times, tokens] {
                assert!(
                    column.windows(2).all(|pair| pair[0] == pair[1]),
                    "{seed} {width}: {column:?} in {lines:#?}"
                );
            }
        }
    }
}

#[test]
fn no_row_is_wider_than_the_terminal_and_mail_is_never_cut() {
    for seed in 0..300 {
        let scene = scene(seed);
        for measure in [one, crate::tape::ascii_cells] {
            for width in 20..=160 {
                let (lines, hits) = agent_rows_with(&scene, room(width, measure), None);
                for (line, hit) in lines.iter().zip(&hits) {
                    let wide: usize = cells(&line.text, measure);
                    assert!(wide <= width, "{seed} {width}: {:?}", line.text);
                    let row = hit.and_then(|id| scene.agents.iter().find(|r| r.agent == id));
                    if let Some(row) = row.filter(|row| row.mail > 0) {
                        let flag = format!("✉ {}", row.mail);
                        assert!(line.text.contains(&flag), "{seed} {width}: {:?}", line.text);
                    }
                }
            }
        }
    }
}

#[test]
fn the_time_of_an_agent_that_ended_does_not_move() {
    for seed in 0..100 {
        let mut scene = scene(seed);
        let ended: Vec<_> = (scene.agents.iter())
            .filter(|row| row.parent.is_some() && !row.active && row.ended.is_some())
            .map(|row| (row.agent, scene.time_of(row)))
            .collect();
        scene.clock(99_000_000);
        for (agent, was) in ended {
            let row = scene.agents.iter().find(|row| row.agent == agent);
            assert_eq!(row.and_then(|row| scene.time_of(row)), was, "{seed}");
        }
    }
}

#[test]
fn mains_time_and_tokens_are_its_turns() {
    let mut scene = scene(1);
    let prompt = View::Prompt {
        agent: MAIN,
        text: "again".to_owned(),
        places: Vec::new(),
        blocks: Vec::new(),
    };
    scene.apply(&View::TurnEnded {
        agent: MAIN,
        how: Ended::Settled,
    });
    scene.clock(20_000_000);
    scene.apply(&prompt);
    scene.clock(20_000_100);
    let turn = crate::working::Turn::began(&scene, 20_000_100, 1);
    let main = |scene: &Scene| {
        let row = scene.agents.iter().find(|row| row.agent == MAIN);
        row.map(|row| spent(scene, row))
    };
    assert_eq!(main(&scene), Some((Some("0s".to_owned()), None)));
    scene.apply(&usage(MAIN, 4, None, 21_400));
    for now in [20_003_100, 20_065_099, 20_065_100] {
        scene.clock(now);
        let working = turn.rows(&scene, now, (true, false), room(100, one));
        let (time, used) = main(&scene).unwrap_or_default();
        let time = time.unwrap_or_default();
        assert!(
            working[0].text.contains(&format!("({time}")),
            "{time}: {:?}",
            working[0].text
        );
        assert_eq!(used.as_deref(), Some("2.0k tokens"));
    }
}

#[test]
fn an_agent_is_named_as_mail_names_it() {
    let mut scene = Scene::default();
    for (id, parent, name) in [
        (0, None, "main"),
        (1, Some(0), "tester"),
        (2, Some(0), "tester"),
        (3, Some(1), "tester"),
        (4, Some(0), "tester"),
    ] {
        scene.apply(&View::AgentAdded {
            agent: AgentId(id),
            parent: parent.map(AgentId),
            name: name.to_owned(),
        });
    }
    let names: Vec<_> = scene.agents.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["main", "tester", "tester#2", "tester", "tester#3"]);
}

/// A model on each of some children: with and without a provider, long and
/// short.
fn modelled(seed: u64) -> Scene {
    let mut scene = scene(seed);
    let mut dice = Dice(seed.wrapping_mul(31).wrapping_add(7));
    let ids = [
        "openai/gpt-6.3-astra",
        "openai/gpt-6.3-astra-mini-preview-2026",
        "kimi/k3.2-flash",
        "zai/glm-5.4",
        "gpt-6.2-sol",
    ];
    let agents: Vec<AgentId> = scene.agents.iter().map(|row| row.agent).collect();
    for agent in agents {
        let pick = match agent {
            MAIN => 0,
            _ => usize::try_from(dice.roll(5)).unwrap_or(0),
        };
        scene.apply(&View::AgentModel {
            agent,
            choice: ModelChoice {
                id: ids[pick].to_owned(),
                effort: (dice.roll(2) == 0).then(|| "high".to_owned()),
            },
            source: Source::Spawn,
        });
    }
    scene
}

/// The cell each row's words start in: its flag, or else its first word.
fn starts(scene: &Scene, lines: &[Line]) -> Vec<usize> {
    let words: Vec<String> = (scene.agents.iter())
        .map(|row| row.status.clone())
        .chain(
            ["✉", "WAIT  ", "RUN   ", "DONE  ", "FAIL  ", "IDLE  "]
                .into_iter()
                .map(str::to_owned),
        )
        .collect();
    (lines.iter())
        .filter(|line| !line.text.contains("more agents"))
        .filter_map(|line| {
            (words.iter())
                .filter_map(|word| {
                    // Words may be cut: their first three letters stay.
                    let head: String = word.chars().take(3).collect();
                    line.text
                        .find(&head)
                        .map(|at| line.text[..at].chars().count())
                })
                .min()
        })
        .collect()
}

/// Every row's words start in the same cell, whoever has a model, at every
/// width. Break: pad each row by its own model.
#[test]
fn every_rows_words_start_in_the_same_cell() {
    let mut seen = 0;
    for seed in 0..80 {
        let scene = modelled(seed);
        for width in 20..=200 {
            scene.held.take();
            let lines = agent_rows(&scene, room(width, one), None);
            let at = starts(&scene, &lines);
            assert!(
                at.windows(2).all(|two| two.first() == two.get(1)),
                "{seed} at {width}: {at:?}\n{}",
                text(&lines)
            );
            seen += at.len();
            for line in &lines {
                assert!(line.text.chars().count() <= width, "{seed} at {width}");
            }
        }
    }
    assert!(seen > 10_000, "{seen}");
}

/// Over starts, ends and scrolls in one turn no column gets narrower, and a
/// narrower form once taken stays. Break: measure the rows shown.
#[test]
fn no_column_gets_narrower_during_a_turn() {
    for seed in 0..80 {
        let mut scene = modelled(seed);
        let mut dice = Dice(seed.wrapping_add(99));
        for width in [48, 70, 100, 160] {
            scene.held.take();
            let mut last = None;
            for step in 0..30 {
                let agents: Vec<AgentId> = scene.agents.iter().map(|row| row.agent).collect();
                let pick = usize::try_from(dice.roll(agents.len() as u64)).unwrap_or(0);
                let agent = agents[pick];
                match dice.roll(4) {
                    0 if agent != MAIN => scene.apply(&View::TurnEnded {
                        agent,
                        how: Ended::Interrupted,
                    }),
                    1 => scene.apply(&usage(agent, dice.roll(40), Some(40), dice.roll(2_000_000))),
                    2 => scene.apply(&View::AgentAdded {
                        agent: AgentId(20 + step),
                        parent: Some(MAIN),
                        name: "x".repeat(1 + usize::try_from(dice.roll(14)).unwrap_or(0)),
                    }),
                    _ => {}
                }
                agent_rows(&scene, room(width, one), Some(agent));
                let held = scene.held.get();
                if let Some(last) = last {
                    assert!(held.not_below(last), "{seed} at {width}: {last:?} {held:?}");
                }
                last = Some(held);
            }
        }
    }
}

/// Main's turn ending and another width both measure anew. Break: keep what
/// was held.
#[test]
fn the_columns_are_measured_anew_after_the_turn_and_on_a_resize() {
    let mut scene = modelled(3);
    agent_rows(&scene, room(100, one), None);
    let first = scene.held.get();
    assert_ne!(first, Held::default());
    scene.apply(&View::TurnEnded {
        agent: MAIN,
        how: Ended::Settled,
    });
    assert_eq!(scene.held.get(), Held::default());
    agent_rows(&scene, room(60, one), None);
    let narrow = scene.held.get();
    agent_rows(&scene, room(100, one), None);
    assert_ne!(scene.held.get(), narrow);
}

/// The id loses its end before the effort or the provider does, and the
/// effort goes only under three letters of the id. Break: cut the whole.
#[test]
fn a_long_model_name_loses_the_end_of_its_id() {
    let mut scene = Scene::default();
    for (agent, parent) in [(MAIN, None), (AgentId(1), Some(MAIN))] {
        scene.apply(&View::AgentAdded {
            agent,
            parent,
            name: "a".to_owned(),
        });
    }
    let choice = |id: &str| ModelChoice {
        id: id.to_owned(),
        effort: Some("high".to_owned()),
    };
    for (agent, id) in [
        (MAIN, "openai/main"),
        (AgentId(1), "openai/gpt-6.3-astra-mini"),
    ] {
        scene.apply(&View::AgentModel {
            agent,
            choice: choice(id),
            source: Source::Spawn,
        });
    }
    let named = model::Named::of(&scene, AgentId(1)).unwrap_or_default();
    let cut = |width| named.cut(width, room(100, one));
    assert_eq!(cut(40), "openai/gpt-6.3-astra-mini·high");
    assert_eq!(cut(26), "openai/gpt-6.3-astra…·high");
    assert_eq!(cut(16), "openai/gpt…·high");
    assert_eq!(cut(15), "openai/gpt-6.3…");
    assert_eq!(cut(12), "openai/gpt-…");
}

fn text(lines: &[Line]) -> String {
    let rows: Vec<&str> = lines.iter().map(|line| line.text.trim_end()).collect();
    rows.join("\n")
}
