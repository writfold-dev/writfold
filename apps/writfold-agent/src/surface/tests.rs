//! The prompt's rows and its cursor.
use super::*;
use writfold_harness_view::cells::cells;
use writfold_harness_view::status::{self, Fields, Held};

fn wide(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

fn room(width: usize) -> Room {
    Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width,
        measure: wide,
    }
}

fn bar(width: usize) -> Vec<Line> {
    let fields = Fields {
        model: Some("scripted mock".into()),
        ..Fields::default()
    };
    let idle = Held::Prompt {
        working: false,
        rows: false,
    };
    status::lines(&fields, idle, None, room(width), 40)
}

/// In open the prompt's frame names it, at a width where the mode stands
/// on the status line's first row and at one where it is on the second.
#[test]
fn the_frame_of_the_prompt_names_open() {
    for width in [119, 60] {
        let fields = Fields {
            mode: writfold_harness::event::Mode::Open,
            ..Fields::default()
        };
        let status = status::lines(&fields, Held::Mail, None, room(width), 40);
        let (rows, _) = typed("", 0).chrome(room(width), status, Vec::new(), None);
        assert!(
            rows.iter().any(|row| row.text.starts_with("── OPEN ──")),
            "{width}"
        );
    }
}

fn typed(text: &str, cursor: usize) -> Surface {
    let mut surface = Surface::new();
    surface.take(Input::Draft {
        text: text.into(),
        cursor,
        pastes: Default::default(),
    });
    surface
}

#[test]
fn the_cursor_follows_wide_letters_and_wraps() {
    let frame =
        typed("ab界", "ab界".len()).frame(Frame::default(), room(8), bar(8), Vec::new(), None);
    assert_eq!(frame.live.get(1).map(|l| l.text.as_str()), Some("❯ ab界"));
    assert_eq!(frame.cursor, Some((1, 6)));
    // Six cells of room: a full first row puts the cursor on the next.
    let frame = typed("abcdef", 6).frame(Frame::default(), room(8), bar(8), Vec::new(), None);
    assert_eq!(frame.cursor, Some((2, 2)));
    assert_eq!(frame.live.get(2).map(|l| l.text.as_str()), Some("  "));
}

/// The command menu sits under the prompt's rules, above the status
/// box, and moves nothing of the prompt: the golden rows are the
/// frame as the operator sees it (`/approvals`).
#[test]
fn the_command_menu_is_golden_under_the_prompt() {
    use writfold_harness::event::Granted;
    use writfold_harness_view::slash::{Known, Menu, rows};
    let given = [Granted {
        id: 1,
        once: false,
        reach: "the network".into(),
        words: "gh pr".into(),
        digest: "sha256:aa11".into(),
    }];
    let mut surface = typed("/approvals", 10);
    let models = writfold_harness_view::models::Models::default();
    let known = Known {
        approvals: &given,
        models: &models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (header, rows) = rows("/approvals", known);
    let menu = Menu::default();
    surface.set_menu(menu.lines((&header, &rows), room(80)));
    let frame = surface.frame(Frame::default(), room(80), bar(80), Vec::new(), None);
    let rows: Vec<&str> = frame.live.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(rows[1], "❯ /approvals");
    assert!(rows[2].starts_with('─'), "{rows:?}");
    assert_eq!(
        &rows[3..6],
        [
            "  commands · enter runs · esc closes",
            "▸ /approvals           the approvals given, with their digests",
            "  /approvals revoke 1  revoke the network: gh pr",
        ]
    );
    assert_eq!(frame.cursor, Some((1, 12)), "the caret stays on the prompt");
}

/// While agent rows show the prompt names who a submit goes to, and the
/// draft and the cursor move right by what it takes; with no child it
/// is the bare `❯`. A wrapped row is indented under the draft.
#[test]
fn the_prompt_names_who_a_submit_goes_to() {
    let surface = typed("go", 2);
    let with = surface.frame(
        Frame::default(),
        room(30),
        bar(30),
        Vec::new(),
        Some("main"),
    );
    assert_eq!(
        with.live.get(1).map(|l| l.text.as_str()),
        Some("❯ To main │ go")
    );
    let head = with.live.get(1);
    assert_eq!(head.map(|l| l.tone), Some(Tone::Accent));
    assert!(
        head.is_some_and(
            |l| l.marks.contains(&(4, Tone::Amber)) && l.marks.contains(&(11, Tone::Faint))
        ),
        "addressee uses Amber and divider uses Faint (#1917): {:?}",
        head.map(|l| &l.marks)
    );
    assert_eq!(with.cursor, Some((1, 2 + 10 + 2)));
    let bare = surface.frame(Frame::default(), room(30), bar(30), Vec::new(), None);
    assert_eq!(bare.live.get(1).map(|l| l.text.as_str()), Some("❯ go"));
    let long = typed(&"a".repeat(30), 30).frame(
        Frame::default(),
        room(20),
        bar(20),
        Vec::new(),
        Some("main"),
    );
    assert_eq!(
        long.live
            .get(2)
            .map(|l| l.text.starts_with("            a")),
        Some(true)
    );
    for line in &long.live {
        assert!(cells(&line.text, wide) <= 20, "{line:?}");
    }
}

#[test]
fn the_footer_never_wraps() {
    let frame = typed("", 0).frame(Frame::default(), room(20), bar(20), Vec::new(), None);
    for line in &frame.live {
        assert!(cells(&line.text, wide) <= 20, "{line:?}");
    }
}

#[test]
fn agent_rows_sit_below_the_status_box() {
    let agents = vec![Line::new(Tone::Dim, "agent row")];
    let frame = typed("", 0).frame(Frame::default(), room(40), bar(40), agents, None);
    assert_eq!(
        frame.live.last().map(|l| l.text.as_str()),
        Some("agent row")
    );
    assert!(
        frame
            .live
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|l| l.text == "─".repeat(40))
    );
    assert!(
        frame
            .live
            .iter()
            .rev()
            .nth(2)
            .is_some_and(|l| l.text.starts_with("  ESC×2 rewind"))
    );
}

#[test]
fn a_long_prompt_scrolls_to_its_cursor_and_the_footer_stays() {
    let text = "line\n".repeat(20);
    let frame =
        typed(&text, text.len()).frame(Frame::default(), room(40), bar(40), Vec::new(), None);
    assert_eq!(frame.live.len(), PROMPT_ROWS + CHROME_ROWS);
    assert_eq!(frame.cursor, Some((PROMPT_ROWS, 2)));
    let footer = frame.live.last();
    assert!(footer.is_some_and(|l| l.text.starts_with("  ESC×2 rewind")));
}

#[test]
fn multiline_mail_indents_under_addressee_and_restores_main_draft() {
    let mut surface = typed("main draft", 4);
    let body = "line one\nline two\nline three";
    surface.take(Input::MailDraft {
        text: body.into(),
        cursor: body.len(),
        pastes: Pastes::default(),
    });
    let frame = surface.frame(
        Frame::default(),
        room(60),
        bar(60),
        Vec::new(),
        Some("reviewer ✉"),
    );
    let lead_width = cells("❯ To reviewer ✉ │ ", wide);
    assert_eq!(
        frame.live.get(1).map(|l| l.text.as_str()),
        Some("❯ To reviewer ✉ │ line one")
    );
    assert_eq!(
        frame.live.get(2).map(|l| l.text.as_str()),
        Some(format!("{}line two", " ".repeat(lead_width - 2 + 2)).as_str())
    );
    assert_eq!(
        frame.live.get(3).map(|l| l.text.as_str()),
        Some(format!("{}line three", " ".repeat(lead_width)).as_str())
    );
    assert_eq!(frame.cursor, Some((3, lead_width + "line three".len())));

    // Taking mail restores the main prompt draft and exact cursor position.
    assert_eq!(surface.take_mail().as_deref(), Some(body));
    let back = surface.frame(
        Frame::default(),
        room(60),
        bar(60),
        Vec::new(),
        Some("main"),
    );
    assert_eq!(
        back.live.get(1).map(|l| l.text.as_str()),
        Some("❯ To main │ main draft")
    );
    assert_eq!(back.cursor, Some((1, cells("❯ To main │ ", wide) + 4)));
}

#[test]
fn mail_paste_word_renders_and_hides_cursor_when_focused() {
    use crate::editor::Draft;
    let mut mail = Draft::default();
    let long = "row\n".repeat(9);
    assert!(mail.paste(&long).is_ok());
    mail.key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Left,
        crossterm::event::KeyModifiers::NONE,
    ));
    let mut surface = typed("main", 4);
    surface.take(Input::MailDraft {
        text: mail.text().to_owned(),
        cursor: mail.before().len(),
        pastes: mail.pastes(),
    });
    assert_eq!(surface.paste_at(), Some(false));
    let frame = surface.frame(
        Frame::default(),
        room(80),
        bar(80),
        Vec::new(),
        Some("reviewer ✉"),
    );
    assert!(
        frame
            .live
            .get(1)
            .is_some_and(|l| l.text.contains("paste 1") && !l.text.contains("row")),
        "{:?}",
        frame.live
    );
    assert_eq!(frame.cursor, None, "cursor is hidden while on a paste");
}
