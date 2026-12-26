//! Every sequence of keys, boxes and pauses up to a bound, against the rule
//! read from the whole history; and that each part of the machine, broken,
//! is found.
use super::*;

/// What can happen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Did {
    /// A letter: text in the prompt.
    Letter,
    /// The key that empties the prompt: Enter, or erasing.
    Empties,
    /// A key that is no text: Esc, an arrow.
    Moves,
    /// A key that opens a list over an empty prompt, or closes it.
    List,
    /// `ctrl+g`.
    Toggle,
    Paste,
    /// A box that came by itself is drawn.
    Comes,
    /// The operator asks for a box, and it is drawn.
    Asks,
}

const ALL: [Did; 8] = [
    Did::Letter,
    Did::Empties,
    Did::Moves,
    Did::List,
    Did::Toggle,
    Did::Paste,
    Did::Comes,
    Did::Asks,
];
/// Both sides of the second, and of the shorter wait.
const WAITS: [u64; 4] = [1, ASKED_MS, QUIET_MS - 1, QUIET_MS];

/// One step as it was: when, what, and where a key went.
#[derive(Clone, Copy, Debug)]
struct Step {
    at: u64,
    did: Did,
    went: Option<Goes>,
}

/// The world: the machine, and the prompt it is told of.
#[derive(Clone, Copy, Debug, Default)]
struct World {
    board: Keyboard,
    now: u64,
    text: bool,
    list: bool,
    boxes: u64,
}

/// A mistake put into the machine before and after each step.
type Plant = fn(&mut Keyboard, &Keyboard);

impl World {
    fn step(&mut self, wait: u64, did: Did, plant: Plant) -> Step {
        self.now += wait;
        let (at, was) = (self.now, self.board);
        let mut went = None;
        match did {
            Did::Comes | Did::Asks => {
                self.boxes += 1;
                let front = Front {
                    nth: self.boxes,
                    turn: 0,
                };
                let asked = (did == Did::Asks).then(|| self.board.keys());
                self.board.shows(front, asked, at);
            }
            Did::Paste => {
                self.board.puts(at);
                self.text = true;
                self.board.prompt(self.text, self.list);
            }
            Did::Letter | Did::Empties | Did::Moves | Did::List | Did::Toggle => {
                let goes = self.board.press(Press {
                    from: at,
                    to: at,
                    toggles: did == Did::Toggle,
                    over: false,
                });
                went = Some(goes);
                if goes == Goes::Prompt {
                    match did {
                        Did::Letter => self.text = true,
                        Did::Empties => self.text = false,
                        Did::List => self.list = !self.list,
                        _ => {}
                    }
                }
                self.board.prompt(self.text, self.list);
            }
        }
        plant(&mut self.board, &was);
        Step { at, did, went }
    }
}

/// Where the rule sends the last key of `past`, read from what happened and
/// from nothing the machine remembers.
fn ruled(past: &[Step], key: Step) -> Goes {
    let shown = past
        .iter()
        .rposition(|step| matches!(step.did, Did::Comes | Did::Asks));
    let Some(shown) = shown else {
        return Goes::Prompt;
    };
    let nth = past.iter().take(shown + 1);
    let front = Front {
        nth: nth
            .filter(|step| matches!(step.did, Did::Comes | Did::Asks))
            .count() as u64,
        turn: 0,
    };
    let to_prompt = |step: &Step| matches!(step.went, Some(Goes::Prompt)) || step.did == Did::Paste;
    // The prompt's text and list after each step.
    let (mut text, mut list, mut held_text) = (false, false, false);
    for (at, step) in past.iter().enumerate() {
        match step.did {
            Did::Letter if to_prompt(step) => text = true,
            Did::Paste => text = true,
            Did::Empties if to_prompt(step) => text = false,
            Did::List if to_prompt(step) => list = !list,
            _ => {}
        }
        held_text |= text && at >= shown;
    }
    let since = past.get(shown + 1..).unwrap_or_default();
    let first = past[shown];
    // Who has it by a key of the operator's: the last of `ctrl+g` and paste.
    let said = (since.iter().rev()).find(|step| matches!(step.did, Did::Toggle | Did::Paste));
    let has = match said {
        Some(step) => step.did == Did::Toggle && step.went == Some(Goes::Taken),
        None => {
            let away = |step: &&Step| to_prompt(step) || step.did == Did::Toggle;
            let last = past.iter().rev().find(away).map(|step| step.at);
            let quiet = last.is_none_or(|at| key.at >= at + QUIET_MS);
            let own = key.at >= first.at + QUIET_MS && quiet;
            let asked = first.did == Did::Asks
                && !since.iter().any(|step| to_prompt(step))
                && key.at >= first.at + ASKED_MS;
            !held_text && !list && (own || asked)
        }
    };
    match (key.did, has) {
        (Did::Toggle, true) => Goes::Given,
        (Did::Toggle, false) => Goes::Taken,
        (_, true) => Goes::Box(front),
        (_, false) => Goes::Prompt,
    }
}

/// Walk every sequence of `left` more steps. The first that breaks the rule.
fn walk(world: World, past: &mut Vec<Step>, left: usize, plant: Plant) -> Option<Vec<Step>> {
    if left == 0 {
        return None;
    }
    for did in ALL {
        for wait in WAITS {
            let mut next = world;
            let step = next.step(wait, did, plant);
            if step.went.is_some_and(|went| went != ruled(past, step)) {
                past.push(step);
                return Some(past.clone());
            }
            past.push(step);
            let found = walk(next, past, left - 1, plant);
            past.pop();
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

#[test]
fn a_box_is_answered_only_by_a_key_pressed_after_it_had_the_keyboard() {
    let broke = walk(World::default(), &mut Vec::new(), 5, |_, _| {});
    assert!(broke.is_none(), "{broke:#?}");
}

fn front(board: &mut Keyboard, change: impl FnOnce(&mut Standing)) {
    if let Some(front) = board.front.as_mut() {
        change(front);
    }
}

#[test]
fn each_part_of_the_rule_broken_is_found() {
    let plants: [(&str, Plant); 9] = [
        ("the last key is forgotten", |board, _| board.typed = None),
        ("the first frame is forgotten", |board, _| {
            front(board, |front| front.shown = 0);
        }),
        ("a list is not looked at", |board, _| board.list = false),
        (
            "a pause is enough after the prompt held text",
            |board, _| {
                front(board, |front| front.waits = false);
            },
        ),
        (
            "the draft of before the box is not looked at",
            |board, was| {
                let new = board.front.map(|f| f.front) != was.front.map(|f| f.front);
                if new {
                    front(board, |front| front.waits = false);
                    board.text = false;
                }
            },
        ),
        (
            "the next box has the keyboard from the last",
            |board, was| {
                let held = was.front.is_some_and(|front| front.held);
                front(board, |front| front.held |= held);
            },
        ),
        ("a key after the command is not looked at", |board, _| {
            let keys = board.keys;
            front(board, |front| front.asked = front.asked.map(|_| keys));
        }),
        (
            "a box that came by itself passes for one asked for",
            |board, _| {
                let keys = board.keys;
                front(board, |front| front.asked = front.asked.or(Some(keys)));
            },
        ),
        ("ctrl+g does not give it back", |board, was| {
            let held = was.front.is_some_and(|front| front.held);
            let same = board.front.map(|f| f.front) == was.front.map(|f| f.front);
            front(board, |front| front.held |= held && same);
        }),
    ];
    for (name, plant) in plants {
        let found = walk(World::default(), &mut Vec::new(), 4, plant);
        assert!(found.is_some(), "not found: {name}");
    }
}

fn press(at: u64) -> Press {
    Press {
        from: at,
        to: at,
        ..Press::default()
    }
}

/// A key that waited to be read is judged by the earliest it can have been
/// pressed, and the next one by when it was read.
#[test]
fn a_key_read_late_is_judged_as_early() {
    let front = Front::default();
    let mut board = Keyboard::default();
    board.shows(front, None, 0);
    let late = Press {
        from: 500,
        to: 1_400,
        ..Press::default()
    };
    assert_eq!(board.press(late), Goes::Prompt);
    assert_eq!(board.press(press(2_399)), Goes::Prompt);
    assert_eq!(board.press(press(3_399)), Goes::Box(front));
}

#[test]
fn nothing_answers_a_box_a_screen_covers_and_the_box_has_the_keyboard_after() {
    let front = Front::default();
    let mut board = Keyboard::default();
    board.shows(front, None, 0);
    assert_eq!(board.press(press(1_000)), Goes::Box(front));
    board.hides();
    assert_eq!(board.press(press(1_100)), Goes::Prompt);
    let mut board = Keyboard::default();
    board.shows(front, None, 0);
    board.hides();
    let over = Press {
        over: true,
        ..press(1_100)
    };
    assert_eq!(board.press(over), Goes::Prompt);
    assert!(!board.holds(1_200));
    board.shows(front, None, 1_200);
    assert_eq!(board.press(press(1_200)), Goes::Box(front));
}

#[test]
fn the_next_question_of_a_queue_waits_anew() {
    let turn = |turn| Front { nth: 1, turn };
    let mut board = Keyboard::default();
    board.shows(turn(0), None, 0);
    assert_eq!(board.press(press(5_000)), Goes::Box(turn(0)));
    board.shows(turn(1), None, 5_010);
    assert_eq!(board.press(press(5_100)), Goes::Prompt);
    assert!(board.soon(5_200) && !board.soon(6_100));
    assert_eq!(board.holder(6_100), Some(turn(1)));
}

#[test]
fn the_row_names_ctrl_g_at_every_width() {
    for width in 60..=160 {
        let room = Room {
            draw: crate::cells::Draw::Full,
            width,
            measure: |_| 1,
        };
        let text = row(room).text;
        assert_eq!(text, "╰─ ctrl+g to answer · keys go to the prompt");
    }
}

#[test]
fn a_box_too_tall_keeps_its_head_and_its_last_row() {
    let rows = |n: usize| -> Vec<Line> {
        (0..n)
            .map(|at| Line::new(Tone::Plain, at.to_string()))
            .collect()
    };
    let texts = |lines: Vec<Line>| lines.into_iter().map(|line| line.text).collect::<Vec<_>>();
    assert_eq!(texts(cut(rows(3), 3)), ["0", "1", "2"]);
    assert_eq!(texts(cut(rows(9), 3)), ["0", "1", "8"]);
    assert_eq!(texts(cut(rows(9), 0)), ["0", "8"]);
}
