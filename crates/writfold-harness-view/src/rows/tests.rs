//! The rows over many rosters and widths: the numbers are whole, they stand
//! in columns, and nothing is wider than the terminal.
use super::*;
use writfold_harness::event::{Spent, Used, View};

const MAIN: AgentId = AgentId::MAIN;

fn one(_: char) -> usize {
    1
}

fn room(width: usize, measure: fn(char) -> usize) -> Room {
    Room {
        draw: crate::markdown::Draw::Full,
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
                    let wide: usize = line.text.chars().map(measure).sum();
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
