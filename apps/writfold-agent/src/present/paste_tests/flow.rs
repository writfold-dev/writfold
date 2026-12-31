//! Sent-prompt rendering, copy expansion, buffered Enter, secret warnings, and
//! `/find` tests (#1467, #1468, #1802).
use super::*;

fn sent_paste_scene() -> (Scene, String, String) {
    use writfold_harness::event::{PasteBlock, View};

    let mut paste_lines = Vec::with_capacity(180);
    for i in 1..=180 {
        if i == 2 {
            paste_lines.push("row 2 \x1b[31mred\x1b[0m \u{202e}bidi".to_owned());
        } else {
            paste_lines.push(format!("pasted line {i}"));
        }
    }
    let body = paste_lines.join("\n");
    let text = format!("look at {body} right here");
    let from = "look at ".len();
    let blocks = vec![PasteBlock {
        from,
        to: from + body.len(),
        number: 1,
        edited: false,
    }];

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
        blocks,
    });
    (scene, text, body)
}

/// #1467: Sent message shows compact paste word + dim `Join::Added` summary
/// row in transcript, full paste behind `│` with line numbers in pager, copies
/// exact raw prompt bytes, double-clicks a paste word to copy that paste alone,
/// and escapes control/bidi chars (P10).
#[test]
fn sent_prompt_renders_compact_and_copies_exact_bytes_and_p10() -> Result<(), String> {
    use crate::select::{Selection, Spot, Unit};
    use writfold_harness_view::{
        cells::{Draw, Room},
        line::Join,
        live::Composer,
        transcript,
    };

    let (scene, text, body) = sent_paste_scene();
    let room = Room {
        draw: Draw::Full,
        width: 100,
        measure: cells,
    };
    let mut composer = Composer::default();
    let (mut rows, mut metas, open_len) = composer.prepare_open_with_meta(&scene, room);
    for i in 0..open_len {
        if let Some(row) = composer.open_row(i) {
            rows.push(row.clone());
        }
        if let Some(meta) = composer.open_meta(i) {
            metas.push(meta.clone());
        }
    }
    assert!(rows.iter().any(|l| l.text.contains("paste 1 · 180 lines")));
    assert!(
        rows.iter()
            .any(|l| l.joins == Join::Added && l.text.contains("180 pasted lines"))
    );
    for l in &rows {
        assert!(!l.text.contains('\x1b') && !l.text.contains('\u{202e}'));
    }

    let prompt_end = rows.iter().rposition(|l| !l.text.is_empty()).unwrap_or(0);
    let mut sel = Selection::at(Spot { row: 0, cell: 0 }, Unit::Cell);
    sel.reach(Spot {
        row: prompt_end,
        cell: 200,
    });
    let copied = sel
        .text_with_meta(|i| rows.get(i), |i| metas.get(i), cells)
        .ok_or("copied sent prompt")?;
    assert_eq!(copied, text);

    let word_col = rows[0]
        .text
        .find("paste 1")
        .ok_or("paste word on prompt row")?;
    let word_sel = Selection::at(
        Spot {
            row: 0,
            cell: word_col + 2,
        },
        Unit::Word,
    );
    let copied_paste = word_sel
        .text_with_meta(|i| rows.get(i), |i| metas.get(i), cells)
        .ok_or("double-click paste copy")?;
    assert_eq!(copied_paste, body);

    let (pager_rows, _, _) = transcript::transcript_with_meta(&scene, room, None);
    assert!(
        pager_rows
            .iter()
            .any(|l| l.text.contains("pasted line 180"))
    );
    assert!(pager_rows.iter().any(|l| l.text.contains('│')));
    for l in &pager_rows {
        assert!(!l.text.contains('\x1b') && !l.text.contains('\u{202e}'));
    }
    Ok(())
}

/// #1468: An `Enter` already buffered behind a bracketed paste inserts a
/// newline and sends nothing; a plain typed `Enter` afterwards sends.
#[test]
fn enter_buffered_after_paste_inserts_newline_and_sends_nothing() -> io::Result<()> {
    let mut table = super::table();
    let body = pasted("log");
    table.event(Event::Paste(body.clone()))?;
    let step = table.event(Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)))?;
    assert_eq!(step, Step::Continue);
    assert_eq!(table.present.surface.typed(), format!("{body}\n"));

    let submit = table.key(KeyCode::Enter)?;
    assert_eq!(submit, Step::Submit(body));
    crate::terminal::overlay(false);
    Ok(())
}

/// #1468: Pasting a likely secret (key prefix, private key, or env var value)
/// shows a quiet non-blocking warning in status news and `!` on the word,
/// never showing the secret bytes; ordinary logs produce no warning.
#[test]
fn pasted_secret_warns_without_blocking_or_showing_secret() -> io::Result<()> {
    let cases = [
        ("key", "sk-proj-SECRETVALUE1234567890abcdef", 3usize),
        ("pem", "-----BEGIN PRIVATE KEY-----", 2usize),
        ("env", "API_TOKEN=supersecretvalue98765", 4usize),
    ];
    let wide = Size {
        width: 140,
        height: 30,
    };
    for (label, secret, line_no) in cases {
        let mut lines: Vec<String> = (1..=8).map(|i| format!("plain log line {i}")).collect();
        lines[line_no - 1] = secret.to_owned();
        let body = lines.join("\n");

        let mut table = super::table();
        let raw = RawEvent::Event {
            event: Event::Paste(body.clone()),
            came_ms: 0,
            read_ms: 0,
        };
        table
            .present
            .input(Input::Terminal(raw), &mut table.screen, &table.scene, wide)?;
        table.present.clock.mark(Cause::Input);
        table
            .present
            .paint(0, &mut table.screen, &table.scene, wide)?;
        assert_eq!(
            table.present.fields.news.secret,
            Some((Some(1), line_no)),
            "{label}: secret line detected"
        );
        let step = table.key(KeyCode::Enter)?;
        assert_eq!(step, Step::Submit(body), "{label}: send is not blocked");

        crate::terminal::overlay(false);
        let drawn = String::from_utf8_lossy(&table.screen.finish()?).into_owned();
        assert!(drawn.contains(&format!("secret (line {line_no})")));
        assert!(!drawn.contains(secret));
        assert!(drawn.contains("! paste 1"));
    }

    let mut plain = super::table();
    plain.event(Event::Paste(pasted("ordinary log")))?;
    assert_eq!(plain.present.fields.news.secret, None);
    crate::terminal::overlay(false);
    Ok(())
}

/// #1802: `/find TEXT` from the prompt opens the pager jumped to the first
/// match with its count; `/find` with no match opens with dim `not found`.
#[test]
fn slash_find_from_prompt_opens_pager_at_match_or_not_found() -> io::Result<()> {
    use writfold_harness::event::View;

    let mut table = super::table();
    table.scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    table.scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: "alpha unique_target_word omega\nsecond unique_target_word here".into(),
    });

    send_chars(&mut table, "/find unique_target_word")?;
    table.key(KeyCode::Enter)?;
    let pager = table
        .present
        .pager
        .as_ref()
        .ok_or_else(|| io::Error::other("/find opens the pager"))?;
    assert!(pager.search.active);
    assert_eq!(pager.search.matches.len(), 2);
    assert_eq!(pager.search.current, Some(0));

    table.key(KeyCode::Char('n'))?;
    assert_eq!(
        table.present.pager.as_ref().map(|p| p.search.current),
        Some(Some(1))
    );
    table.key(KeyCode::Esc)?;
    assert!(table.present.pager.is_none());

    send_chars(&mut table, "/find completely_absent_phrase")?;
    table.key(KeyCode::Enter)?;
    let pager = table
        .present
        .pager
        .as_ref()
        .ok_or_else(|| io::Error::other("pager opens for not found"))?;
    assert!(pager.search.matches.is_empty());
    table.key(KeyCode::Esc)?;
    crate::terminal::overlay(false);
    Ok(())
}
