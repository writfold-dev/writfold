//! The frames of docs/design/pastes.md that this release has (#1464): the
//! prompt and its status lines, at 119 and 60 columns, in colour and in
//! ASCII without it. `WRITFOLD_BLESS=1 cargo test -p writfold-agent
//! pastes::golden` writes them anew.
use crate::{edge::Input, editor::Draft, surface::Surface, theme};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    status::{self, Fields, Held, News, Pay, Place, Share, Size},
    tape::render_lines,
};

/// What is done to the draft, one after the other.
enum Act {
    Type(&'static str),
    Paste(usize),
    Key(KeyCode),
}

const ASKS: &str = "Why does the run stop at the second batch? ";

fn log(lines: usize) -> String {
    "2026-12-25 09:14:02 INFO  loader: one batch\n".repeat(lines)
}

/// The screen's bottom after `acts`: the prompt, its rules and the status.
fn shown(acts: &[Act], width: usize, ascii: bool) -> String {
    let mut draft = Draft::default();
    let mut news = News::default();
    for act in acts {
        (news.folded, news.removed) = (None, None);
        match act {
            Act::Type(text) => drop(draft.insert(text)),
            Act::Paste(lines) => {
                let folded = draft.paste(&log(*lines)).ok().and_then(|put| put.folded);
                news.folded = folded.map(|(lines, characters)| Size { lines, characters });
            }
            Act::Key(code) => {
                draft.key(KeyEvent::new(*code, KeyModifiers::NONE));
                news.removed = draft.take_removed();
            }
        }
    }
    let mut surface = Surface::new();
    surface.take(Input::Draft {
        text: draft.text().to_owned(),
        cursor: draft.before().len(),
        pastes: draft.pastes(),
    });
    surface.set_fill(!ascii);
    let room = Room {
        draw: Draw::Full,
        width,
        measure: if ascii {
            theme::ascii_cells
        } else {
            theme::cells
        },
    };
    let held = match surface.paste_at() {
        Some(open) => Held::Paste { open },
        None => Held::Prompt {
            working: false,
            rows: false,
        },
    };
    news.pay = Some(Pay::Plan);
    let share = |label: &str, left| Share {
        label: label.to_owned(),
        left,
        instead: None,
        alone: false,
    };
    let fields = Fields {
        place: Place {
            folder: Some("~/src/harbor".to_owned()),
            branch: Some("fix/load-batches".to_owned()),
            ..Place::default()
        },
        model: Some("gpt-6.3-astra".to_owned()),
        effort: Some("medium".to_owned()),
        plan: Some(share("weekly", 38)),
        context: Some(share("context", 74)),
        news,
        ..Fields::default()
    };
    let status = status::lines(&fields, held, None, room, 42);
    let (rows, cursor) = surface.chrome(room, status, Vec::new(), None);
    let caret = match surface.paste_at() {
        Some(false) => "no cursor: on a paste".to_owned(),
        _ => format!("cursor at row {}, column {}", cursor.0, cursor.1),
    };
    let title = format!("{width} columns{}", if ascii { ", ascii" } else { "" });
    render_lines(&format!("{title} - {caret}"), &rows, ascii)
}

/// A frame of the design: its name, what each of its screens is after, and
/// the widths it is drawn at.
type Frame = (&'static str, Vec<Vec<Act>>, [usize; 2]);

fn frames() -> Vec<Frame> {
    use Act::{Key, Paste, Type};
    let left = || Key(KeyCode::Left);
    let sentence = || vec![Type(ASKS), Paste(180)];
    let goes_on = || vec![Type(ASKS), Paste(180), Type(" Nobody else uses the store.")];
    let several = || {
        vec![
            Type("The log in "),
            Paste(180),
            Type(" is from before "),
            Paste(41),
            Type(" and the settings of both runs are "),
            Paste(96),
            Type(". Which of the two changed the order?"),
        ]
    };
    let on_second = || {
        // Back over the words after it and the third paste, onto the second.
        let back = ". Which of the two changed the order?".len();
        let between = " and the settings of both runs are ".len();
        let mut acts = several();
        // Onto the third and off it are two steps.
        acts.extend((0..back + between + 3).map(|_| left()));
        acts
    };
    let (on, before, gone) = (
        || vec![Type(ASKS), Paste(180), left()],
        || vec![Type(ASKS), Paste(180), left(), left()],
        || vec![Type(ASKS), Paste(180), left(), Key(KeyCode::Backspace)],
    );
    vec![
        ("one", vec![sentence(), goes_on()], [119, 60]),
        ("narrow", vec![sentence()], [40, 40]),
        ("several", vec![several(), on_second()], [119, 60]),
        ("steps", vec![sentence(), on(), before(), gone()], [119, 60]),
    ]
}

#[test]
fn the_frames_of_the_design_are_as_their_golden_files() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/pastes");
    let bless = std::env::var_os("WRITFOLD_BLESS").is_some();
    let mut differs = Vec::new();
    for (name, states, widths) in frames() {
        // `one60` is `one` at 60, and `ascii` is every frame without colour.
        for (suffix, ascii) in [("", false), ("-ascii", true)] {
            let mut widths = widths.to_vec();
            widths.dedup();
            let made: String = (widths.iter())
                .flat_map(|&width| states.iter().map(move |acts| shown(acts, width, ascii)))
                .collect();
            let path = format!("{dir}/{name}{suffix}.txt");
            if bless {
                drop(std::fs::write(&path, &made));
            }
            if std::fs::read_to_string(&path).ok().as_deref() != Some(made.as_str()) {
                differs.push(path);
            }
        }
    }
    assert!(
        differs.is_empty(),
        "look, then WRITFOLD_BLESS=1: {differs:?}"
    );
}
