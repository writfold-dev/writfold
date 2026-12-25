//! A folded paste through the reader and the loop together (#1464).
use super::*;
use crate::{edge::Reader, theme::cells};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;
use writfold_harness_view::clock::Cause;

const SIZE: Size = Size {
    width: 100,
    height: 30,
};

struct Table {
    reader: Reader,
    present: Present,
    screen: Inline<Vec<u8>>,
    scene: Scene,
    now: u64,
}

fn table() -> Table {
    Table {
        reader: Reader::new(Arc::default()),
        present: Present::new(Fields::default(), cells),
        screen: Inline::new(Vec::new()),
        scene: Scene::default(),
        now: 0,
    }
}

impl Table {
    /// The reader's inputs for one event, one at a time through the loop,
    /// each followed by a frame; the steps the loop asks for.
    fn event(&mut self, event: Event) -> io::Result<Vec<Step>> {
        let mut steps = Vec::new();
        for input in self.reader.read(event) {
            steps.push(
                self.present
                    .input(input, &mut self.screen, &self.scene, SIZE)?,
            );
            self.now = self.now.saturating_add(1_000);
            self.present.clock.mark(Cause::Input);
            self.present
                .paint(self.now, &mut self.screen, &self.scene, SIZE)?;
        }
        Ok(steps)
    }

    fn key(&mut self, code: KeyCode) -> io::Result<Vec<Step>> {
        self.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }
}

/// A command word, and lines enough to fold under it.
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
            let steps = table.key(KeyCode::Enter)?;
            let sent = steps
                .iter()
                .any(|step| *step == Step::Submit(pasted(first)));
            assert!(sent, "{first:?} after {typed:?}: {steps:?}");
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
