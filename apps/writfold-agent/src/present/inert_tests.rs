//! Every character a terminal acts on, and every tag, through every place a
//! prompt is drawn (#1461): no row holds one, before the painter's own net.
use super::sent::Sent;
use crate::{edge::Input, surface::Surface, theme::cells};
use writfold_harness::{event::View, id::AgentId};
use writfold_harness_view::{
    decide::escape,
    inert,
    layout::Room,
    line::Line,
    markdown::Draw,
    scene::Scene,
    sessions::{self, Session, Sessions},
    transcript::transcript,
    working,
};

fn room(width: usize) -> Room {
    Room {
        draw: Draw::Full,
        width,
        measure: cells,
    }
}

/// The texts: one for each character, among letters, and one with lines.
fn texts() -> Vec<String> {
    let every = (0..=0x9f_u32)
        .chain([0x61c, 0x200b, 0x200e, 0x200f, 0xfeff])
        .chain(0x202a..=0x202e)
        .chain(0x2066..=0x2069)
        .chain(0xe0000..=0xe007f)
        .filter_map(char::from_u32)
        .filter(|&c| !matches!(c, ' '..='~'));
    let mut texts: Vec<String> = every.map(|c| format!("ab{c}cd")).collect();
    texts.push("\x1b]52;c;aGk=\x07\n\t\x1b[2J\u{202e}tail\r".to_owned());
    texts
}

/// Whether a row holds what a terminal would act on or a tag. The cells of
/// a tab are spaces when painted.
fn acts(row: &str) -> bool {
    row.chars()
        .any(|c| inert::acts(c) || ('\u{e0000}'..='\u{e007f}').contains(&c))
}

/// The first row of `rows` that holds what it must not, or that there is
/// none at all: what is wrong, in words.
fn wrong(place: &str, text: &str, rows: &[Line]) -> Option<String> {
    if rows.is_empty() {
        return Some(format!("{place}: {text:?} drew nothing"));
    }
    (rows.iter().find(|row| acts(&row.text)))
        .map(|row| format!("{place}: {text:?} gave {:?}", row.text))
}

fn prompt_rows(text: &str) -> Vec<Line> {
    let mut surface = Surface::new();
    surface.take(Input::Draft {
        text: text.into(),
        cursor: text.len(),
    });
    surface.chrome(room(80), Vec::new(), Vec::new(), None).0
}

fn mail_rows(text: &str) -> Vec<Line> {
    let mut surface = Surface::new();
    surface.take(Input::MailDraft {
        text: text.into(),
        cursor: text.len(),
    });
    surface.chrome(room(80), Vec::new(), Vec::new(), None).0
}

/// The transcript, which the pager, a resumed session and an opened agent
/// lay out too.
fn sent_rows(agent: AgentId, text: &str) -> Vec<Line> {
    let mut scene = Scene::default();
    scene.apply(&View::Prompt {
        agent,
        text: text.into(),
        places: Vec::new(),
    });
    scene.apply(&View::Waiting {
        texts: vec![text.into()],
    });
    let mut rows = transcript(&scene, room(80), None);
    rows.extend(transcript(&scene, room(30), Some(agent)));
    rows.extend(working::waiting(&scene.waiting, room(80)));
    rows
}

/// The rows of a prompt on its way, and of one held for the session's start.
fn pending_rows(text: &str) -> Vec<Line> {
    let mut sent = Sent::default();
    sent.told(text, 0);
    sent.tick(1_000);
    let mut rows = sent.rows(room(80));
    rows.extend(working::waiting(&[text.to_owned()], room(80)));
    rows
}

#[test]
fn no_place_that_draws_a_prompt_holds_what_a_terminal_acts_on() {
    for text in texts() {
        assert_eq!(wrong("prompt", &text, &prompt_rows(&text)), None);
        assert_eq!(wrong("mail", &text, &mail_rows(&text)), None);
        assert_eq!(wrong("sent", &text, &sent_rows(AgentId::MAIN, &text)), None);
        assert_eq!(
            wrong("a child's", &text, &sent_rows(AgentId(1), &text)),
            None
        );
        assert_eq!(wrong("on its way", &text, &pending_rows(&text)), None);
        let row = super::flat(&text);
        assert!(!acts(&row), "the rewind list: {row:?}");
        let listed = Sessions {
            header: String::new(),
            all: vec![Session {
                id: "s-1".into(),
                when: "now".into(),
                prompts: 1,
                first: Some(text.clone()),
                end: "settled".into(),
                program: false,
                off: None,
            }],
        };
        let (_, rows) = sessions::rows(&listed, "/resume ").unwrap_or_default();
        for row in rows {
            assert!(!acts(&row.middle), "/resume: {:?}", row.middle);
        }
        let named = escape(&text);
        assert!(!acts(&named), "a note or a title: {named:?}");
    }
}

/// The warning tone is on what is named, in the prompt and after it is sent,
/// and a tab is four cells a copy gives back.
#[test]
fn what_is_named_is_toned_and_a_tab_is_kept() {
    use writfold_harness_view::{line::Tone, tab};
    let toned = |rows: &[Line]| -> Vec<String> {
        rows.iter()
            .flat_map(|line| line.runs())
            .filter(|(tone, _)| *tone == Tone::Warn)
            .map(|(_, text)| text.to_owned())
            .collect()
    };
    let text = "a\t\x1bb";
    for rows in [prompt_rows(text), sent_rows(AgentId::MAIN, text)] {
        assert!(
            toned(&rows).contains(&"\\x1b".to_owned()),
            "{:?}",
            toned(&rows)
        );
        let row = rows.iter().find(|row| row.text.contains("\\x1b"));
        let row = row.map(|row| tab::restored(&row.text)).unwrap_or_default();
        assert!(row.contains("a\t\\x1bb"), "{row:?}");
    }
}

/// The cursor's cell is counted over what is drawn: after a tab, and after a
/// character named as text.
#[test]
fn the_cursor_stands_right_on_a_row_with_a_tab_and_with_a_name() {
    use writfold_harness_view::{live::Frame, tab};
    let at = |text: &str, cursor: usize| {
        let mut surface = Surface::new();
        surface.take(Input::Draft {
            text: text.into(),
            cursor,
        });
        let frame = surface.frame(Frame::default(), room(40), Vec::new(), Vec::new(), None);
        let (row, column) = frame.cursor.unwrap_or_default();
        let text = (frame.live.get(row)).map(|line| tab::shown(&line.text).into_owned());
        (text.unwrap_or_default(), column)
    };
    // The cursor before the `b`.
    assert_eq!(at("a\tbc", 2), ("❯ a    bc".to_owned(), 7));
    assert_eq!(at("a\x1bbc", 2), ("❯ a\\x1bbc".to_owned(), 7));
}
