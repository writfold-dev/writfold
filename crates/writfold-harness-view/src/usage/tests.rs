//! The screen's laws, over made-up sessions of every shape. Each names the
//! deliberate break that must fail it.
use super::*;
use crate::cells::{Measure, cells};
mod calendar;
mod limits;
mod shares;

use writfold_harness::{
    event::{Spent, Used, View},
    id::AgentId,
};

fn one(_: char) -> usize {
    1
}

fn room(width: usize, measure: Measure) -> Room {
    Room {
        draw: crate::cells::Draw::Full,
        width,
        measure,
    }
}

/// A small, fixed stream of numbers: the sessions are the same every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, of: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.checked_rem(of).unwrap_or(0)
    }

    fn count(&mut self) -> Option<u64> {
        let size: [u64; 4] = [1, 1_000, 100_000, 10_000_000];
        let at = usize::try_from(self.roll(4)).unwrap_or(0);
        let size = size.get(at).copied().unwrap_or(1);
        (self.roll(4) > 0).then(|| self.roll(size.saturating_mul(90)))
    }
}

/// A session and the counts its agents were given.
fn session(dice: &mut Dice) -> (Scene, Vec<Spent>) {
    let names = [
        "main",
        "reviewer",
        "a-tester-with-a-name-longer-than-its-column",
        "界界界界界界界界界界界界",
        "x",
    ];
    let mut scene = Scene::default();
    let mut given = Vec::new();
    let agents = usize::try_from(dice.roll(6)).unwrap_or(0);
    for (at, name) in (0..).zip(names).take(agents) {
        let agent = AgentId(at);
        scene.apply(&View::AgentAdded {
            agent,
            parent: (at > 0).then_some(AgentId::MAIN),
            name: name.into(),
        });
        let requests = dice.roll(2_000);
        let spent = Spent {
            requests,
            answered: requests,
            failed: 0,
            granted: (at > 0 && dice.roll(2) == 0).then(|| dice.roll(2_000)),
            used: Used {
                total: None,
                input: dice.count(),
                cached: dice.count(),
                output: dice.count(),
                written: None,
                after: None,
            },
        };
        given.push(spent);
        scene.apply(&View::Usage {
            agent,
            spent,
            context: dice.count(),
        });
    }
    (scene, given)
}

/// A record of every shape: young or old, with gaps and huge days.
fn past(dice: &mut Dice) -> Past {
    let today = 20_000 + i64::try_from(dice.roll(800)).unwrap_or(0);
    let age = i64::try_from(dice.roll(500)).unwrap_or(0);
    let mut days = std::collections::BTreeMap::new();
    for _ in 0..dice.roll(60) {
        let back = i64::try_from(dice.roll(364)).unwrap_or(0).min(age);
        let day = Day {
            tokens: dice.count().unwrap_or(0),
            requests: 1 + dice.roll(40_000),
        };
        days.insert(today - back, day);
    }
    let names = [
        "gpt-6.3-astra",
        "a-model-with-a-name-far-longer-than-any-column-is",
        "界界界",
    ];
    let many = usize::try_from(dice.roll(4)).unwrap_or(0);
    let models = (names.iter().take(many))
        .map(|name| ByModel {
            provider: String::new(),
            name: (*name).to_owned(),
            requests: dice.roll(100_000),
            days: dice.roll(400),
            input: dice.count().unwrap_or(0),
            cached: dice.count().unwrap_or(0),
            output: dice.count().unwrap_or(0),
        })
        .collect();
    Past {
        stated: Default::default(),
        today,
        days,
        first: (dice.roll(8) > 0).then_some(today - age),
        models,
        unreported: dice.roll(20),
        torn: dice.roll(3),
        kept: "~/.local/state/writfold/usage".to_owned(),
        today_providers: Vec::new(),
    }
}

fn about(dice: &mut Dice) -> About {
    let page = "https://chatgpt.com/settings/usage".to_owned();
    About {
        provider: "OpenAI",
        now: 0,
        zone: 0,
        key_page: None,
        codex: None,
        model: Some("gpt-6.3-astra".into()),
        window: (dice.roll(3) > 0).then_some(1_050_000),
        cut_at: dice.roll(2).saturating_mul(120_000),
        sign_in: match dice.roll(3) {
            0 => None,
            1 => Some(SignIn::Key),
            _ => Some(SignIn::Plan { page }),
        },
        cells: [Cells::Tones, Cells::Bars, Cells::Digits][dice.roll(3) as usize],
        record: match dice.roll(5) {
            0 => Record::Reading,
            1 => Record::Off,
            _ => Record::Read(past(dice)),
        },
        unrecorded: (dice.roll(5) == 0).then(|| "Permission denied (os error 13)".into()),
        refused: (dice.roll(3) == 0).then(|| {
            let words = "the limit is reached. It resets at a time the provider stated.";
            ("main".to_owned(), 19, words.to_owned())
        }),
        providers: Vec::new(),
        today_providers: Vec::new(),
    }
}

/// How wide `letter` is where the glyphs are mapped to ASCII, and two cells
/// for a wide one.
fn mapped(letter: char) -> usize {
    crate::glyph::mapped_cells(letter).unwrap_or_else(|| wide(letter))
}

fn wide(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

/// Break: do not cut the names to fit (`columns.name` kept), or drop the
/// last resort of `marked`.
#[test]
fn no_row_is_wider_than_the_width() {
    let mut dice = Dice(0x9e37_79b9);
    for _ in 0..200 {
        let (scene, _) = session(&mut dice);
        let about = about(&mut dice);
        for width in 40..=130 {
            for measure in [wide as Measure, mapped] {
                let room = room(width, measure);
                // Before `body` cuts anything: every row fits as laid.
                let laid = [
                    session::rows(&scene, &about, room),
                    overview::rows(&scene, &about, room),
                    models::rows(&about.record, room),
                ];
                for line in laid.iter().flatten() {
                    let used = cells(&line.text, room.measure);
                    assert!(used <= width, "{width}: {used} {:?}", line.text);
                }
                for line in screen(&Reading::default(), &scene, &about, room, 16, None) {
                    assert!(cells(&line.text, room.measure) <= width, "{:?}", line.text);
                }
            }
        }
    }
}

fn count(number: Option<u64>) -> Option<String> {
    let text = crate::live::tokens(number?);
    Some(text.trim_end_matches(" tokens").to_owned())
}

/// The table's rows of a body: the heading, the agents, the rule and the sum.
fn table(rows: &[Line]) -> Vec<&Line> {
    (rows.iter())
        .skip_while(|line| !line.text.starts_with("  agent"))
        .take_while(|line| !line.text.is_empty())
        .filter(|line| line.text.trim() != "not reported")
        // The row under an agent: what its budget was spent by.
        .filter(|line| !line.text.ends_with(" sent") && !line.text.ends_with(" failed"))
        .collect()
}

/// The cell after the last cell of each word of a row's numbers, by where
/// the word ends.
fn ends(line: &Line, room: Room) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut word = String::new();
    for letter in line.text.chars().chain([' ']) {
        if letter == ' ' {
            if !word.is_empty() {
                out.push((at, std::mem::take(&mut word)));
            }
        } else {
            word.push(letter);
        }
        at += (room.measure)(letter);
    }
    out
}

/// Break: pad a number column on the left by the text's bytes, or set the
/// numbers left in their column.
#[test]
fn the_columns_line_up() {
    let mut dice = Dice(0x1234_5678);
    for _ in 0..300 {
        let (scene, given) = session(&mut dice);
        if given.iter().all(|spent| spent.requests == 0) {
            continue;
        }
        for width in [40, 60, 79, 80, 100] {
            let room = room(width, wide);
            let rows = session::rows(&scene, &About::default(), room);
            let table = table(&rows);
            let head = table
                .first()
                .map(|line| ends(line, room))
                .unwrap_or_default();
            // Each column ends where the last word of its heading ends.
            let columns: Vec<usize> = (head.iter())
                .filter(|(_, word)| ["answered", "in", "cached", "out"].contains(&word.as_str()))
                .map(|(at, _)| *at)
                .collect();
            assert_eq!(columns.len(), if width >= 80 { 4 } else { 3 });
            let name = columns.first().copied().unwrap_or(0).saturating_sub(14);
            for line in table.iter().skip(1).filter(|line| !line.text.contains('─')) {
                let words = ends(line, room);
                for (at, (end, word)) in words.iter().enumerate() {
                    // `of` a child's budget, the share after the count, or a
                    // child's first/later input breakdown on its sub-row (#1066).
                    let prev = at.checked_sub(1).and_then(|i| words.get(i));
                    let budget = word == "of"
                        || (words.get(at + 1))
                            .is_some_and(|(_, next)| next == "of" || next.starts_with('('))
                        || prev.is_some_and(|(_, w)| w == "first" || w == "later");
                    let number = word.starts_with(|c: char| c.is_ascii_digit());
                    if *end > name && number && !budget {
                        assert!(columns.contains(end), "{width}: {word} in {:?}", line.text);
                    }
                }
            }
        }
    }
}

/// Break: count an unreported count as zero, or leave an agent out of the sum.
#[test]
fn the_sum_row_is_the_sum_of_what_was_reported() {
    let mut dice = Dice(0x0bad_cafe);
    for _ in 0..500 {
        let (scene, given) = session(&mut dice);
        let asked: Vec<&Spent> = given.iter().filter(|spent| spent.requests > 0).collect();
        if asked.is_empty() {
            continue;
        }
        let sum = |pick: fn(&Spent) -> Option<u64>| {
            let reported: Vec<u64> = asked.iter().filter_map(|spent| pick(spent)).collect();
            count((!reported.is_empty()).then(|| reported.iter().sum()))
        };
        let requests: u64 = asked.iter().map(|spent| spent.requests).sum();
        let want: Vec<String> = [
            Some("reported".to_owned()),
            Some(requests.to_string()),
            sum(|spent| spent.used.input),
            sum(|spent| spent.used.cached),
            sum(|spent| spent.used.output),
        ]
        .into_iter()
        .flatten()
        .collect();
        let rows = session::rows(&scene, &About::default(), room(100, wide));
        let last = table(&rows).last().map(|line| line.text.clone());
        // The share is its own test.
        let got: Vec<String> = (last.unwrap_or_default().split_whitespace())
            .filter(|word| !word.starts_with('('))
            .map(str::to_owned)
            .collect();
        assert_eq!(got, want);
    }
}

fn texts(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

/// The rows of a screen that scroll.
fn shown(screen: &[Line], page: usize) -> Vec<&str> {
    texts(screen).into_iter().skip(2).take(page).collect()
}

/// Break: step a page by the whole page and one more, or clamp a row short
/// of the end.
#[test]
fn scrolling_never_loses_a_row() {
    let mut dice = Dice(0x5eed);
    for _ in 0..40 {
        let (scene, _) = session(&mut dice);
        let about = about(&mut dice);
        let room = room(100, wide);
        let body = body(Tab::Overview, &scene, &about, room);
        for height in 6..=30 {
            let page = page(height);
            for step in [Key::Down, Key::PageDown] {
                let mut reading = Reading::default();
                let mut seen: Vec<&str> = Vec::new();
                let mut next = 0;
                loop {
                    let painted = screen(&reading, &scene, &about, room, height, None);
                    assert_eq!(painted.len(), height);
                    let (top, end) = reading.window(body.len(), page);
                    assert!(top <= next, "{height}: rows {next}..{top} were skipped");
                    let want: Vec<&str> = texts(&body).into_iter().skip(top).take(page).collect();
                    assert_eq!(shown(&painted, end - top), want);
                    seen.extend(texts(&body).into_iter().take(end).skip(next));
                    next = end;
                    let was = reading;
                    reading.key(step, body.len(), page);
                    if reading == was {
                        break;
                    }
                }
                assert_eq!(seen, texts(&body), "height {height} by {step:?}");
            }
        }
    }
}

#[test]
fn the_keys_move_within_the_body_and_the_tabs_listed() {
    let mut reading = Reading::default();
    for (key, window) in [
        (Key::Down, (1, 11)),
        (Key::PageDown, (10, 20)),
        (Key::Bottom, (20, 30)),
        (Key::Down, (20, 30)),
        (Key::PageUp, (11, 21)),
        (Key::Up, (10, 20)),
        (Key::Number(1), (10, 20)),
        (Key::Number(4), (10, 20)),
        (Key::Top, (0, 10)),
        (Key::Up, (0, 10)),
    ] {
        reading.key(key, 30, 10);
        assert_eq!(reading.window(30, 10), window, "{key:?}");
        assert_eq!(reading.tab(), Tab::Overview);
    }
    // The tabs go round, and another tab starts at its top.
    for (key, tab) in [
        (Key::Right, Tab::Session),
        (Key::Right, Tab::Models),
        (Key::Right, Tab::Overview),
        (Key::Left, Tab::Models),
        (Key::Number(2), Tab::Session),
    ] {
        reading.key(Key::Bottom, 30, 10);
        reading.key(key, 30, 10);
        assert_eq!(
            (reading.tab(), reading.window(30, 10)),
            (tab, (0, 10)),
            "{key:?}"
        );
    }
    // A taller screen keeps the first shown row in view and leaves no gap.
    reading.key(Key::Bottom, 30, 10);
    assert_eq!(reading.window(30, 25), (5, 30));
    assert_eq!(reading.window(30, 10), (20, 30));
}

/// Break: round the meter up without the clamp, which fills it at 96%.
#[test]
fn the_context_meter_is_honest_at_its_ends() {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    let about = About {
        window: Some(1_000),
        ..About::default()
    };
    let mut was = 0;
    for used in 0..=1_100 {
        let spent = Spent {
            requests: 1,
            answered: 1,
            ..Spent::default()
        };
        scene.apply(&View::Usage {
            agent: AgentId::MAIN,
            spent,
            context: Some(used),
        });
        for (width, size) in [(100, 24), (60, 12)] {
            let rows = session::rows(&scene, &about, room(width, one));
            let lit: usize = rows.iter().map(|l| l.text.matches('▪').count()).sum();
            assert_eq!(lit == 0, used == 0, "{used}");
            assert_eq!(lit == size, used >= 1_000, "{used}");
            if width == 100 {
                assert!(lit >= was, "{used}");
                was = lit;
            }
        }
    }
}
