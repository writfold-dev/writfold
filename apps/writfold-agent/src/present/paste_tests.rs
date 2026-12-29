//! A folded paste through the single owner (#1464, #1796).
use super::*;
use crate::{
    edge::{Input, look::RawEvent},
    theme::cells,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use writfold_harness_view::clock::Cause;

const SIZE: Size = Size {
    width: 100,
    height: 30,
};

struct Table {
    present: Present,
    screen: Inline<Vec<u8>>,
    scene: Scene,
    now: u64,
}

fn table() -> Table {
    Table {
        present: Present::new(Fields::default(), cells),
        screen: Inline::new(Vec::new()),
        scene: Scene::default(),
        now: 0,
    }
}

impl Table {
    fn event(&mut self, event: Event) -> io::Result<Step> {
        let raw = RawEvent::Event {
            event,
            came_ms: self.now,
            read_ms: self.now,
        };
        let step = self
            .present
            .input(Input::Terminal(raw), &mut self.screen, &self.scene, SIZE)?;
        self.now = self.now.saturating_add(1_000);
        self.present.clock.mark(Cause::Input);
        self.present
            .paint(self.now, &mut self.screen, &self.scene, SIZE)?;
        Ok(step)
    }

    fn key(&mut self, code: KeyCode) -> io::Result<Step> {
        self.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }
}

fn pasted(first: &str) -> String {
    format!("{first}{}", "\nPASTELINE".repeat(8))
}

#[test]
fn a_prompt_that_begins_with_a_paste_is_a_prompt() -> io::Result<()> {
    let firsts = [
        "/quit",
        "/new",
        "/mode flow",
        "/kb why",
        "/tmp is full",
        "\n\n/quit",
        "/model x",
    ];
    for first in firsts {
        for typed in ["", "  "] {
            let mut table = table();
            for letter in typed.chars() {
                table.key(KeyCode::Char(letter))?;
            }
            table.event(Event::Paste(pasted(first)))?;
            let step = table.key(KeyCode::Enter)?;
            assert_eq!(
                step,
                Step::Submit(pasted(first)),
                "{first:?} after {typed:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn no_frame_draws_a_folded_pastes_lines() -> io::Result<()> {
    let mut table = table();
    table.event(Event::Paste(pasted("first")))?;
    for code in [
        KeyCode::Char('a'),
        KeyCode::Left,
        KeyCode::Left,
        KeyCode::Char('b'),
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Backspace,
    ] {
        table.key(code)?;
    }
    crate::terminal::overlay(false);
    let drawn = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
    assert!(drawn.contains("paste 1"), "the word was drawn");
    assert!(
        !drawn.contains("PASTELINE"),
        "a frame drew the paste unfolded"
    );
    Ok(())
}
