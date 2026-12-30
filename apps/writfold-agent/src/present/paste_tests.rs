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

fn with_child() -> Table {
    use writfold_harness::event::View;
    let mut table = table();
    table.scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    table.scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "reviewer".into(),
    });
    table.scene.apply(&View::AgentStatus {
        agent: AgentId(1),
        status: "reading".into(),
    });
    table
}

fn send_chars(table: &mut Table, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        table.key(KeyCode::Char(ch))?;
    }
    Ok(())
}

#[test]
fn child_mail_sends_three_lines_and_keeps_main_draft() -> io::Result<()> {
    let mut table = with_child();
    let mut recall = crate::recall::Recall::default();
    recall.remember("old history entry");
    table.present.reader.set_recall(recall);
    send_chars(&mut table, "keep me")?;
    for _ in 0..3 {
        table.key(KeyCode::Left)?;
    }
    // Open child list and enter mail mode; verify Esc restores draft.
    table.key(KeyCode::Down)?;
    table.key(KeyCode::Char('m'))?;
    send_chars(&mut table, "discard")?;
    table.event(Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)))?;
    send_chars(&mut table, "line two")?;
    table.key(KeyCode::Esc)?;
    assert_eq!(table.present.surface.typed(), "keep me");

    // Re-enter mail, compose 3 lines (Alt+Enter + Ctrl+J), verify Up stays in mail.
    table.key(KeyCode::Char('m'))?;
    table.key(KeyCode::Up)?;
    send_chars(&mut table, "path: tests/data/torn.idx")?;
    table.event(Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)))?;
    send_chars(&mut table, "err: bad header")?;
    table.event(Event::Key(KeyEvent::new(
        KeyCode::Char('j'),
        KeyModifiers::CONTROL,
    )))?;
    send_chars(&mut table, "run index::rebuild")?;
    let step = table.key(KeyCode::Enter)?;
    assert_eq!(
        step,
        Step::Mail(
            AgentId(1),
            "path: tests/data/torn.idx\nerr: bad header\nrun index::rebuild".into()
        )
    );
    // Main prompt draft and cursor survive after sending too.
    table.key(KeyCode::Esc)?;
    table.key(KeyCode::Char('!'))?;
    assert_eq!(table.present.surface.typed(), "keep! me");
    crate::terminal::overlay(false);
    Ok(())
}

#[test]
fn child_mail_folds_long_paste_and_sends_full_text() -> io::Result<()> {
    let mut table = with_child();
    table.key(KeyCode::Down)?;
    table.key(KeyCode::Char('m'))?;
    let body = pasted("first");
    table.event(Event::Paste(body.clone()))?;
    table.key(KeyCode::Left)?;
    assert_eq!(table.present.surface.paste_at(), Some(false));
    let step = table.key(KeyCode::Enter)?;
    assert_eq!(step, Step::Mail(AgentId(1), body));
    crate::terminal::overlay(false);
    let drawn = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
    assert!(drawn.contains("paste 1"), "folded paste shown in mail");
    assert!(
        !drawn.contains("PASTELINE"),
        "mail frame did not draw unfolded paste"
    );
    Ok(())
}
