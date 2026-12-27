//! What the keyboard knows of the lists and the screens (#551): every way
//! into one and out of it, by a key, by a press and by itself. The events are
//! placed in order, with no thread and no clock.
use super::{
    load_tests::{SIZE, Table, table},
    *,
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::time::{Duration, Instant};
use writfold_harness::{
    event::View,
    id::{AgentId, CallId, RequestId},
    turn::Ended,
};

const MAIN: AgentId = AgentId::MAIN;
const CHILD: AgentId = AgentId(1);

/// One event of the operator's, or what the loop hears.
#[derive(Clone, Copy, Debug)]
enum Do {
    Key(KeyCode),
    Ctrl(char),
    /// The terminal's last row but this many.
    Press(u16),
    Line(&'static str),
    Hears(fn() -> View),
}
use Do::{Ctrl, Hears, Key, Line, Press};

impl Table {
    /// Read, then taken, as the loop keeps up.
    fn event(&mut self, event: Event, at: Instant) -> io::Result<(Vec<Input>, Vec<Step>)> {
        let inputs = self.reader.read_at(event, at);
        let steps = self.take(inputs.clone())?;
        Ok((inputs, steps))
    }

    fn does(&mut self, what: Do) -> io::Result<()> {
        let code = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let events = match what {
            Key(key) => vec![code(key)],
            Ctrl(letter) => vec![Event::Key(KeyEvent::new(
                KeyCode::Char(letter),
                KeyModifiers::CONTROL,
            ))],
            Press(up) => [MouseEventKind::Down, MouseEventKind::Up]
                .map(|kind| {
                    Event::Mouse(MouseEvent {
                        kind: kind(MouseButton::Left),
                        column: 6,
                        row: u16::try_from(SIZE.height).unwrap_or_default() - 1 - up,
                        modifiers: KeyModifiers::NONE,
                    })
                })
                .to_vec(),
            Line(text) => (text.chars().map(KeyCode::Char))
                .chain([KeyCode::Enter])
                .map(code)
                .collect(),
            Hears(view) => {
                self.scene.apply(&view());
                Vec::new()
            }
        };
        for event in events {
            self.event(event, Instant::now())?;
        }
        Ok(())
    }

    /// The inputs that `code` gives a moment after the last frame, and the
    /// steps they lead to.
    fn soon(&mut self, code: KeyCode) -> io::Result<(Vec<Input>, Vec<Step>)> {
        let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        self.event(event, Instant::now() + Duration::from_millis(50))
    }
}

/// A session with one child at work, in the full screen.
fn session() -> io::Result<Table> {
    let mut table = table("")?;
    table.screen.go_full(SIZE.height)?;
    table.shared.set_full(true);
    table.present.how.mouse = true;
    let views = [
        View::AgentAdded {
            agent: MAIN,
            parent: None,
            name: "main".into(),
        },
        View::Prompt {
            agent: MAIN,
            text: "look".into(),
            places: Vec::new(),
        },
        View::AgentAdded {
            agent: CHILD,
            parent: Some(MAIN),
            name: "child".into(),
        },
        View::AgentStatus {
            agent: CHILD,
            status: "reading".into(),
        },
    ];
    for view in &views {
        table.scene.apply(view);
    }
    table.paint(100)?;
    Ok(table)
}

fn asked() -> View {
    View::Asked {
        request: RequestId(1),
        agent: CHILD,
        call: CallId(7),
        place: 0,
        tool: "run".into(),
        subject: "rm -rf build".into(),
        argv: None,
        question: None,
        detail: Box::default(),
    }
}

fn over() -> View {
    View::TurnEnded {
        agent: MAIN,
        how: Ended::Settled,
    }
}

const ESC: Do = Key(KeyCode::Esc);
const DOWN: Do = Key(KeyCode::Down);
const ENTER: Do = Key(KeyCode::Enter);

/// Every way into a list or a screen the session can stand under.
const IN: [(&str, &[Do]); 12] = [
    ("the agent list, by down", &[DOWN]),
    ("the agent list, by a press", &[Press(0)]),
    ("an agent, by enter", &[DOWN, ENTER]),
    ("an agent, by ctrl+t", &[Ctrl('t')]),
    ("an agent, by two presses", &[Press(0), Press(0)]),
    ("an agent, by down and a press", &[DOWN, Press(0)]),
    ("a line of mail", &[DOWN, Key(KeyCode::Char('m'))]),
    (
        "a line of mail, by a press",
        &[Press(0), Key(KeyCode::Char('m'))],
    ),
    ("a stop that waits", &[Press(0), Key(KeyCode::Char('x'))]),
    ("the prompts to rewind to", &[ESC, ESC]),
    ("the pager, by ctrl+o", &[Ctrl('o')]),
    ("the pager, by /help", &[Line("/help")]),
];

/// The keys an operator presses there, and those that answer a box.
const KEYS: [KeyCode; 8] = [
    KeyCode::Char('j'),
    KeyCode::Char('k'),
    KeyCode::Char('1'),
    KeyCode::Char('y'),
    KeyCode::Up,
    KeyCode::Char('x'),
    KeyCode::Char('y'),
    KeyCode::Enter,
];

fn boxed(inputs: &[Input]) -> bool {
    inputs.iter().any(|input| matches!(input, Input::Box(..)))
}

fn answers(steps: &[Step]) -> bool {
    steps.iter().any(|step| matches!(step, Step::Answer(_)))
}

/// A box that comes while one is open, and a quiet second later the keys.
#[test]
fn a_box_takes_no_key_while_a_list_or_a_screen_is_open() -> io::Result<()> {
    for (name, way) in IN {
        for code in KEYS {
            let mut table = session()?;
            for what in way {
                table.does(*what)?;
            }
            table.paint(200)?;
            table.does(Hears(asked))?;
            table.paint(300)?;
            table.paint(2_000)?;
            assert!(!table.shared.boxed(), "{name}: the box waits");
            let (inputs, steps) = table.soon(code)?;
            crate::terminal::overlay(false);
            assert!(!boxed(&inputs), "{name}, {code:?}: {inputs:?}");
            assert!(!answers(&steps), "{name}, {code:?}: {steps:?}");
        }
    }
    Ok(())
}

/// The same with the box there first, before the list is opened.
#[test]
fn a_list_opened_over_a_box_keeps_its_keys() -> io::Result<()> {
    for (name, way) in IN {
        let mut table = session()?;
        // A key just now: the box does not have the keyboard yet.
        table.does(ESC)?;
        table.does(Key(KeyCode::Char('a')))?;
        table.does(Key(KeyCode::Backspace))?;
        table.does(Hears(asked))?;
        table.paint(200)?;
        // The box stands over the agent rows' screen as before.
        for what in way {
            table.does(*what)?;
        }
        table.paint(300)?;
        table.paint(2_000)?;
        let (inputs, steps) = table.soon(KeyCode::Char('y'))?;
        crate::terminal::overlay(false);
        assert!(!boxed(&inputs), "{name}: {inputs:?}");
        assert!(!answers(&steps), "{name}: {steps:?}");
    }
    Ok(())
}

/// Every way out: the keys, a press on the root, and the end of the turn.
#[test]
fn a_box_has_the_keyboard_a_second_after_the_list_is_gone_and_not_before() -> io::Result<()> {
    let list = [DOWN];
    let press = [Press(0)];
    let agent = [Ctrl('t')];
    let rewind = [ESC, ESC];
    let pager = [Ctrl('o')];
    let help = [Line("/help")];
    let outs: [(&str, &[Do], Do); 15] = [
        ("the list, esc", &list, ESC),
        ("the list, q", &list, Key(KeyCode::Char('q'))),
        ("the list, ctrl+c", &list, Ctrl('c')),
        ("the list, a press on the root", &list, Press(1)),
        ("the list, the turn ends", &list, Hears(over)),
        ("the pressed list, esc", &press, ESC),
        ("the pressed list, a press on the root", &press, Press(1)),
        ("the pressed list, the turn ends", &press, Hears(over)),
        ("an agent, esc", &agent, ESC),
        ("an agent, a press on the root", &agent, Press(1)),
        ("an agent, the turn ends", &agent, Hears(over)),
        ("the prompts, esc", &rewind, ESC),
        ("the pager, ctrl+o", &pager, Ctrl('o')),
        ("the pager, q", &pager, Key(KeyCode::Char('q'))),
        ("/help, esc", &help, ESC),
    ];
    for (name, way, out) in outs {
        for late in [false, true] {
            let mut table = session()?;
            for what in way {
                table.does(*what)?;
            }
            table.paint(200)?;
            table.does(Hears(asked))?;
            table.paint(300)?;
            table.paint(2_000)?;
            table.does(out)?;
            table.paint(2_010)?;
            table.paint(if late { 3_100 } else { 2_020 })?;
            let (inputs, _) = table.soon(KeyCode::Char('1'))?;
            crate::terminal::overlay(false);
            assert_eq!(boxed(&inputs), late, "{name}, late {late}: {inputs:?}");
        }
    }
    Ok(())
}

/// The input thread reads nothing while one of these is with the loop, and
/// goes on when it is taken: what each opens or closes is known by then.
#[test]
fn the_next_key_waits_for_what_opens_or_closes_a_list() -> io::Result<()> {
    let ways: [(&[Do], Do); 9] = [
        (&[], DOWN),
        (&[], Ctrl('t')),
        (&[DOWN], ENTER),
        (&[DOWN], ESC),
        (&[DOWN], Key(KeyCode::Char('m'))),
        (&[ESC], ESC),
        (&[ESC, ESC], Key(KeyCode::Up)),
        (&[ESC, ESC], ENTER),
        (&[ESC, ESC], ESC),
    ];
    for (way, last) in ways {
        let mut table = session()?;
        for what in way {
            table.does(*what)?;
        }
        let key = match last {
            Key(code) => KeyEvent::new(code, KeyModifiers::NONE),
            Ctrl(letter) => KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL),
            Press(_) | Line(_) | Hears(_) => continue,
        };
        let inputs = table.reader.read(Event::Key(key));
        assert!(table.shared.menu_out(), "{way:?} {last:?}: {inputs:?}");
        table.take(inputs)?;
        crate::terminal::overlay(false);
        assert!(!table.shared.menu_out(), "{way:?} {last:?}");
    }
    for up in [0, 1, 20] {
        let mut table = session()?;
        let press = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 6,
            row: 29 - up,
            modifiers: KeyModifiers::NONE,
        });
        let inputs = table.reader.read(press);
        assert!(table.shared.menu_out(), "a press at {up}");
        table.take(inputs)?;
        assert!(!table.shared.menu_out(), "a press at {up}");
    }
    Ok(())
}

/// The loop takes a box's key by its own list, too: `ctrl+g` alone gives a
/// box the keyboard while one is open.
#[test]
fn a_box_key_is_taken_over_a_list_only_after_ctrl_g() -> io::Result<()> {
    use writfold_harness_view::decide::Key as Answer;
    for given in [false, true] {
        for way in [[DOWN, DOWN], [ESC, ESC]] {
            let mut table = session()?;
            for what in way {
                table.does(what)?;
            }
            table.does(Hears(asked))?;
            table.paint(300)?;
            table.paint(2_000)?;
            if given {
                table.does(Ctrl('g'))?;
                table.paint(2_010)?;
                table.paint(4_000)?;
            }
            let front = table.present.ask.drawn_front();
            let front = front.ok_or_else(|| io::Error::other("no box"))?;
            let input = Input::Box(front, Answer::Digit(1));
            let mut steps = table.take(vec![input])?;
            steps.extend(table.take(vec![Input::Box(front, Answer::Enter)])?);
            crate::terminal::overlay(false);
            assert_eq!(answers(&steps), given, "{way:?}, given {given}: {steps:?}");
        }
    }
    Ok(())
}

/// The keyboard hears of a list as soon as the input that opened or closed it
/// is taken, before the next frame.
#[test]
fn the_keyboard_hears_of_a_list_at_the_end_of_the_input() -> io::Result<()> {
    let ways: [(&[Do], Do); 4] = [
        (&[DOWN], ESC),
        (&[Press(0)], Press(1)),
        (&[Ctrl('t')], ESC),
        (&[ESC, ESC], ESC),
    ];
    for (way, out) in ways {
        let mut table = session()?;
        assert!(!table.shared.opened(), "{way:?}");
        for what in way {
            table.does(*what)?;
        }
        assert!(table.shared.opened(), "{way:?}: open");
        table.does(out)?;
        crate::terminal::overlay(false);
        assert!(!table.shared.opened(), "{way:?}: closed");
    }
    Ok(())
}

/// The frame that says that the box has the keyboard ends the reader's rest,
/// once: a key pressed on seeing it is then no older than it.
#[test]
fn the_frame_that_gives_the_keyboard_lets_the_reader_look() -> io::Result<()> {
    let mut table = session()?;
    table.does(Hears(asked))?;
    table.paint(300)?;
    let looks = |table: &mut Table, now| -> io::Result<bool> {
        table.shared.rested();
        table.paint(now)?;
        Ok(!table.shared.resting())
    };
    assert!(!looks(&mut table, 900)?, "its second runs");
    assert!(looks(&mut table, 2_000)?, "it has the keyboard now");
    assert!(!looks(&mut table, 2_100)?, "and has it still");
    crate::terminal::overlay(false);
    Ok(())
}
