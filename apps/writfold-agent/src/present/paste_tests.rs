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
fn no_frame_draws_a_folded_pastes_lines_until_the_cursor_is_on_it() -> io::Result<()> {
    let mut table = table();
    table.event(Event::Paste(pasted("first")))?;
    // Typing after the paste leaves it folded with no card open.
    for code in [KeyCode::Char('a'), KeyCode::Char('b')] {
        table.key(code)?;
    }
    crate::terminal::overlay(false);
    let before = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
    assert!(before.contains("paste 1"), "the word was drawn");
    assert!(
        !before.contains("PASTELINE"),
        "a frame drew the paste while cursor was off it"
    );

    // Moving onto the paste opens its preview card (#1465).
    let mut on_paste = self::table();
    on_paste.event(Event::Paste(pasted("first")))?;
    on_paste.key(KeyCode::Left)?;
    assert_eq!(on_paste.present.surface.paste_at(), Some(false));
    crate::terminal::overlay(false);
    let on = String::from_utf8_lossy(&on_paste.screen.finish()?).into_owned();
    assert!(on.contains("paste 1"), "card header drawn");
    assert!(on.contains("PASTELINE"), "card preview lines drawn");
    assert!(on.contains("more lines"), "card summarizes omitted lines");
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

/// #1465: Unfolding a paste with `Tab`, editing inside it, and folding back
/// marks it `edited`, updates its line/char count, and sends the edited bytes.
#[test]
fn unfold_edit_fold_updates_word_and_sends_edited_bytes() -> io::Result<()> {
    let mut table = self::table();
    let body = pasted("alpha");
    table.event(Event::Paste(body))?;
    // Move onto paste and unfold with Tab.
    table.key(KeyCode::Left)?;
    assert_eq!(table.present.surface.paste_at(), Some(false));
    table.key(KeyCode::Tab)?;
    assert_eq!(table.present.surface.paste_at(), Some(true));
    // Move inside the unfolded paste, type, and fold back with Esc.
    table.key(KeyCode::Right)?;
    send_chars(&mut table, "XYZ")?;
    table.key(KeyCode::Esc)?;
    assert_eq!(table.present.surface.paste_at(), None);

    let pastes = crate::edge::reader_pastes(&table.present.reader);
    assert_eq!(pastes.folded.len(), 1);
    assert!(
        pastes.folded[0].block.edited,
        "edited flag set after editing unfolded paste"
    );

    let step = table.key(KeyCode::Enter)?;
    assert!(
        matches!(&step, Step::Submit(sent) if sent.contains("XYZ")),
        "edited bytes sent: {step:?}"
    );
    crate::terminal::overlay(false);
    let drawn = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
    assert!(drawn.contains("edited"), "word showed edited label");
    Ok(())
}

#[cfg(test)]
fn assert_card_variants(surface: &crate::surface::Surface) {
    let narrow = writfold_harness_view::cells::Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width: 60,
        measure: cells,
    };
    let card_tall = surface.paste_card(narrow, 30);
    let card_short = surface.paste_card(narrow, 10);
    assert!(card_tall.len() > 2, "tall card shows preview rows");
    assert_eq!(card_short.len(), 1, "short card fits in one row");
    assert!(
        card_tall
            .iter()
            .any(|l| l.text.contains("An @name inside a paste is text")),
        "card carries @name note"
    );
    for line in card_tall.iter().chain(card_short.iter()) {
        assert!(!line.text.contains('\x1b') && !line.text.contains('\u{202e}'));
    }
}

/// #1465 (P2 & P10): Opening the card, unfolding, folding, and opening the
/// paste pager leave the draft bytes and paste ranges intact; control/bidi
/// bytes are escaped in every drawn surface (card, unfolded, pager).
#[test]
fn p2_and_p10_hold_across_card_unfolded_and_paste_pager() -> io::Result<()> {
    let mut table = self::table();
    let tricky = format!(
        "line0 @Cargo.toml \x1b[31mred\x1b[0m \u{202e}bidi{}",
        "\nDETAIL_ROW".repeat(12)
    );
    send_chars(&mut table, "check ")?;
    table.event(Event::Paste(tricky))?;
    send_chars(&mut table, " please")?;
    let bytes_before = table.present.surface.typed().to_owned();
    let blocks_before: Vec<_> = crate::edge::reader_pastes(&table.present.reader)
        .folded
        .into_iter()
        .map(|f| f.block)
        .collect();

    for _ in 0..8 {
        table.key(KeyCode::Left)?;
    }
    assert_eq!(table.present.surface.paste_at(), Some(false));
    assert_card_variants(&table.present.surface);

    table.key(KeyCode::Tab)?;
    assert_eq!(table.present.surface.paste_at(), Some(true));
    table.key(KeyCode::Tab)?;
    assert_eq!(table.present.surface.paste_at(), None);
    table.key(KeyCode::Left)?;
    assert_eq!(table.present.surface.paste_at(), Some(false));
    table.event(Event::Key(KeyEvent::new(
        KeyCode::Char('o'),
        KeyModifiers::CONTROL,
    )))?;
    assert!(table.present.pager.is_some());
    table.key(KeyCode::Esc)?;
    assert!(table.present.pager.is_none());

    assert_eq!(table.present.surface.typed(), bytes_before);
    let blocks_after: Vec<_> = crate::edge::reader_pastes(&table.present.reader)
        .folded
        .into_iter()
        .map(|f| f.block)
        .collect();
    assert_eq!(blocks_after, blocks_before);
    table.key(KeyCode::Right)?;
    assert_eq!(table.present.surface.paste_at(), None);
    table.event(Event::Key(KeyEvent::new(
        KeyCode::Char('o'),
        KeyModifiers::CONTROL,
    )))?;
    assert!(table.present.pager.is_some());
    table.key(KeyCode::Esc)?;

    crate::terminal::overlay(false);
    let drawn = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
    assert!(!drawn.contains("\x1b[31mred") && !drawn.contains('\u{202e}'));
    Ok(())
}

/// #1466: Taking a queued prompt back (`GivenBack`) and `/rewind` restore
/// pasted blocks folded in the editor with their exact ranges.
#[test]
fn take_back_and_rewind_restore_paste_blocks_folded() -> Result<(), String> {
    use writfold_harness::event::{PasteBlock, View};

    let mut present = Present::new(Fields::default(), cells);
    let body = pasted("log line");
    let text = format!("before {body} after");
    let blocks = vec![PasteBlock {
        from: "before ".len(),
        to: "before ".len() + body.len(),
        number: 1,
        edited: true,
    }];

    // Take back via `load_prompt_with_blocks` (used by GivenBack & Rewind).
    crate::present::input::load_prompt_with_blocks(&mut present, text.clone(), blocks.clone());
    assert_eq!(present.surface.typed(), text);
    let restored = crate::edge::reader_pastes(&present.reader);
    assert_eq!(restored.folded.len(), 1);
    assert_eq!(
        restored.folded[0].block.from..restored.folded[0].block.to,
        blocks[0].from..blocks[0].to
    );
    assert!(restored.folded[0].block.edited);

    // Scene rewind also carries blocks in its prompt history.
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: text.clone(),
        places: Vec::new(),
        blocks: blocks.clone(),
    });
    let (prompt_text, prompt_blocks) = scene.prompts.last().ok_or("prompt recorded")?;
    assert_eq!(prompt_text, &text);
    assert_eq!(prompt_blocks, &blocks);
    Ok(())
}

mod flow;
