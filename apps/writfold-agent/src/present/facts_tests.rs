//! What the screen owner knows of lists and screens (#551, #1796): every way
//! into one and out of it, by a key, by a press, and by itself. All events
//! run synchronously through the single owner with no clock and no threads.
use super::{
    load_tests::{SIZE, Table, table},
    *,
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use writfold_harness::{
    event::View,
    id::{AgentId, CallId, RequestId},
    turn::Ended,
};

const MAIN: AgentId = AgentId::MAIN;
const CHILD: AgentId = AgentId(1);

#[derive(Clone, Copy, Debug)]
enum Do {
    Key(KeyCode),
    Ctrl(char),
    Press(u16),
    Line(&'static str),
    Hears(fn() -> View),
}
use Do::{Ctrl, Hears, Key, Line, Press};

impl Table {
    fn event_ms(&mut self, event: Event, ms: u64) -> io::Result<Step> {
        self.raw_event(event, ms)
    }

    fn does(&mut self, what: Do) -> io::Result<()> {
        let now = self.present.owner.now();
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
            self.event_ms(event, now)?;
        }
        Ok(())
    }

    fn soon(&mut self, code: KeyCode) -> io::Result<(bool, Step)> {
        let at = self.present.owner.now().saturating_add(50);
        let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let held_before = self.present.owner.holder_at(at).is_some()
            && !self.present.paging()
            && self.present.rewind.is_none();
        let step = self.event_ms(event, at)?;
        Ok((held_before, step))
    }
}

fn session() -> io::Result<Table> {
    let mut table = table("")?;
    table.screen.go_full(SIZE.height)?;
    table.present.local.full = true;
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
            blocks: Vec::new(),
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

fn answers(step: &Step) -> bool {
    matches!(step, Step::Answer(_))
}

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
            assert!(!table.present.owner.boxed(), "{name}: the box waits");
            let (held, step) = table.soon(code)?;
            crate::terminal::overlay(false);
            assert!(!held, "{name}, {code:?}");
            assert!(!answers(&step), "{name}, {code:?}: {step:?}");
        }
    }
    Ok(())
}

#[test]
fn a_list_opened_over_a_box_keeps_its_keys() -> io::Result<()> {
    for (name, way) in IN {
        let mut table = session()?;
        table.does(ESC)?;
        table.does(Key(KeyCode::Char('a')))?;
        table.does(Key(KeyCode::Backspace))?;
        table.does(Hears(asked))?;
        table.paint(200)?;
        for what in way {
            table.does(*what)?;
        }
        table.paint(300)?;
        table.paint(2_000)?;
        let (held, step) = table.soon(KeyCode::Char('y'))?;
        crate::terminal::overlay(false);
        assert!(!held, "{name}");
        assert!(!answers(&step), "{name}: {step:?}");
    }
    Ok(())
}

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
            let (held, _) = table.soon(KeyCode::Char('1'))?;
            crate::terminal::overlay(false);
            assert_eq!(held, late, "{name}, late {late}");
        }
    }
    Ok(())
}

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
            assert_eq!(
                steps.iter().any(answers),
                given,
                "{way:?}, given {given}: {steps:?}"
            );
        }
    }
    Ok(())
}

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
        assert!(!table.present.owner.opened(), "{way:?}");
        for what in way {
            table.does(*what)?;
        }
        assert!(table.present.owner.opened(), "{way:?}: open");
        table.does(out)?;
        crate::terminal::overlay(false);
        assert!(!table.present.owner.opened(), "{way:?}: closed");
    }
    Ok(())
}

#[test]
fn the_frame_that_gives_the_keyboard_lets_the_reader_look() -> io::Result<()> {
    let mut table = session()?;
    table.does(Hears(asked))?;
    table.paint(300)?;
    let looks = |table: &mut Table, now| -> io::Result<bool> {
        table.present.reader_wake.rested();
        table.paint(now)?;
        Ok(!table.present.reader_wake.resting())
    };
    assert!(!looks(&mut table, 900)?, "its second runs");
    assert!(looks(&mut table, 2_000)?, "it has the keyboard now");
    assert!(!looks(&mut table, 2_100)?, "and has it still");
    crate::terminal::overlay(false);
    Ok(())
}
