//! The status line (#560, #949, #1380): three rows under the prompt in three
//! columns. Left where the session is, in the middle how it runs, right what
//! is left of the plan and of the context; on the last row the keys that act
//! now and one place for news.
//!
//! ```text
//!   ~/src/harbor                               auto     asks beyond the work tree       weekly     38% left   ▰▰▰▰▱▱▱▱▱▱
//!   fix/timeout-default  2 changed             gpt-6.3-astra  medium                    context    74% left   ▰▰▰▰▰▰▰▱▱▱
//!   esc esc rewind   shift+tab mode   ctrl+o output                                     Using ChatGPT plan
//! ```
//!
//! What is shown depends on the width alone, never on a value, so that a
//! value that changes moves nothing. The arithmetic is [`cells`]'s; the
//! widths and the order of the news are in `docs/design/statusline.md`.
pub mod cells;
mod copy;
mod hints;
mod keys;
mod mode;
mod news;
mod place;
mod row;
mod share;
pub use cells::{Columns, Form, Level, columns, form, left, level};
pub use copy::{Copying, Picked, copy_row};
pub use hints::{help_only, hints, whole_request};
pub use news::{News, OpenRows, Pay};
pub use place::Place;
pub use share::Share;

use crate::{
    decide::Deciding,
    layout::{self, Room},
    line::{Line, Tone},
    list,
    picker::{Key, Mode},
};
use row::Row;
use writfold_harness::event::Mode as Asked;

/// How full a window is, in percent, rounded up: it never reads emptier
/// than it is.
pub fn percent(used: u64, window: u64) -> Option<u8> {
    let filled = used.checked_mul(100)?.checked_add(window.checked_sub(1)?)?;
    u8::try_from(filled.checked_div(window)?.min(100)).ok()
}

/// What the line says. What is not known is not shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fields {
    pub place: Place,
    /// The mode in force: the line always names it (#1297).
    pub mode: Asked,
    /// The network was allowed while the mode asks to leave the sandbox.
    pub network: bool,
    pub model: Option<String>,
    /// The effort asked of the model, when it is not the model's own.
    pub effort: Option<String>,
    /// What is left of the session's provider (#1115).
    pub plan: Option<Share>,
    /// What is left before the context is cut.
    pub context: Option<Share>,
    pub news: News,
}

impl Default for Fields {
    fn default() -> Self {
        Fields {
            place: Place::default(),
            mode: Asked::Auto,
            network: false,
            model: None,
            effort: None,
            plan: None,
            context: None,
            news: News::default(),
        }
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The first two rows: the three columns of the place, of how it runs and
/// of what is left.
fn above(fields: &Fields, columns: Columns, room: Room) -> [Row; 2] {
    let (mut first, mut second) = (Row::new(room), Row::new(room));
    place::draw((&mut first, &mut second), &fields.place, columns, room);
    let middle = match columns.middle {
        Some(_) => &mut first,
        None => &mut second,
    };
    mode::name(middle, fields.mode, columns, room);
    if columns.middle.is_some() {
        mode::words(&mut first, fields.mode, fields.network, columns);
    }
    if let Some(model) = &fields.model {
        let said = (model.as_str(), fields.effort.as_deref());
        mode::model(&mut second, said, columns, room);
    }
    if columns.shares() {
        if let Some(plan) = &fields.plan {
            plan.draw(&mut first, columns, room);
        }
        if let Some(context) = &fields.context {
            context.draw(&mut second, columns, room);
        }
    }
    [first, second]
}

/// The last row: the keys of who has them, and the place for news. `asked`
/// is the question of a stop that waits.
fn last(fields: &Fields, held: Held, asked: Option<&str>, columns: Columns, room: Room) -> Row {
    let mut row = Row::new(room);
    if let Some(copy @ Copying::Failed(_)) = &fields.news.copy {
        let inside = Room {
            width: columns.edge(),
            ..room
        };
        for (tone, text) in copy_row(copy, ("  ", None), &[], inside).runs() {
            row.push(tone, text);
        }
        return row;
    }
    if let Some(asked) = asked.filter(|_| held == Held::Confirm) {
        keys::question(&mut row, asked, &hints(held), columns, room);
        return row;
    }
    // A box says its own keys on its own last row.
    let keys = if matches!(fields.news.copy, Some(Copying::Selecting(_))) {
        vec![hints::drop_it()]
    } else if matches!(held, Held::Decide(_)) {
        vec![whole_request()]
    } else {
        hints(held)
    };
    keys::draw(
        &mut row,
        held,
        &keys,
        (cells::LEFT, columns.keys_end()),
        room,
    );
    let besides = news::Besides {
        mode: fields.mode,
        network: fields.network,
        shares: [fields.plan.as_ref(), fields.context.as_ref()],
    };
    let entry = news::entry(&fields.news, &besides, columns, room);
    if !entry.is_empty() {
        row.to(columns.right);
        for (tone, text) in entry {
            row.push(tone, &text);
        }
    }
    row
}

/// The three rows for `room`, none wider than it less the free cell at its
/// right edge. `held` names who has the keys.
pub fn lines(fields: &Fields, held: Held, asked: Option<&str>, room: Room) -> [Line; 3] {
    let columns = columns(room.width);
    let inside = room.width.saturating_sub(1);
    let [first, second] = above(fields, columns, room);
    let third = last(fields, held, asked, columns, room);
    [first, second, third].map(|row| row.done(inside))
}

/// A key a hint names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressed {
    /// Esc at the prompt: interrupt what runs.
    Interrupt,
    /// Shift+Tab: the next mode.
    Mode,
    /// Ctrl+O: the pager.
    Output,
    /// Ctrl+C: clear the draft, or leave.
    Clear,
    /// `y`, while a stop waits for its answer.
    Confirm,
    /// Every other key, which keeps the agent.
    Decline,
    /// A scrolling key of an opened agent's transcript.
    Scroll,
    /// A key of the picker, in the mode that shows the hint.
    Pick(Key),
    /// A key of the decision box.
    Choose,
    /// A key of a list under the prompt.
    Menu(list::Key),
    /// ← and → on the effort slider.
    Slide,
    /// Ctrl+S at the list of models.
    Allow,
    /// Tab in the command list.
    Complete,
    /// Esc, where it closes what is open.
    Close,
    /// Alt+Enter: a line break in the prompt.
    Newline,
    /// Up on an empty prompt.
    Recall,
    /// PgUp or PgDn in the pager.
    Page,
    /// `g` or `G` in the pager.
    Ends,
    /// Left, right, Tab and the numbers: another tab of `/usage`.
    Turn,
}

/// One hint: the keys it names and what it says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hint {
    pub pressed: &'static [Pressed],
    /// The keys as written, and what they do.
    pub keys: &'static str,
    pub does: &'static str,
}

impl Hint {
    /// The hint as the status line has it: `esc interrupt`.
    pub fn text(&self) -> String {
        match self.keys {
            // A fact beside the keys, with none of its own.
            "" => self.does.to_owned(),
            keys => format!("{keys} {}", self.does),
        }
    }
}

/// Who has the keys now, for the hints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    /// The prompt: whether something is running and agent rows show.
    Prompt {
        working: bool,
        rows: bool,
    },
    List,
    Open,
    /// A stop waits for `y`.
    Confirm,
    /// One line of mail is being written for an agent.
    Mail,
    /// The decision box has the keys (#551).
    Decide(Deciding),
    /// The command list shows (#847).
    Menu,
    /// The effort slider, or the sentence of a model without one (#1375).
    Slider {
        levels: bool,
    },
    /// The list of models with the slider of the one in focus under it;
    /// `levels` when that model has a slider.
    Models {
        levels: bool,
    },
    /// The rewind list shows.
    Rewind,
    /// The prompt names picked paths (#1050), and no list is open.
    Paths {
        count: usize,
        working: bool,
    },
    /// The file list under `@` shows; `folder` when the focus is on one.
    Files {
        folder: bool,
    },
    /// The prompt's editor: keys only `/help` names.
    Editing,
    /// The pager.
    Pager,
    /// The `/usage` screen (#961).
    Usage,
}

/// The picker mode a held state is.
pub fn mode_of(held: Held) -> Mode {
    match held {
        Held::Prompt { .. }
        | Held::Decide(_)
        | Held::Menu
        | Held::Slider { .. }
        | Held::Models { .. }
        | Held::Rewind
        | Held::Files { .. }
        | Held::Paths { .. }
        | Held::Editing
        | Held::Pager
        | Held::Usage => Mode::Off,
        Held::List | Held::Confirm | Held::Mail => Mode::List,
        Held::Open => Mode::Open,
    }
}

/// The pager's last row: `what` it shows, then as many whole hints as fit.
pub fn paged(what: &str, room: Room) -> Line {
    let line = layout::fit_line(Line::new(Tone::Dim, what), room);
    with_hints(line, &hints(Held::Pager), room)
}

fn cells_of(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// `line` with as many of `hints` as fit, from the first; none is cut.
fn with_hints(mut line: Line, hints: &[Hint], room: Room) -> Line {
    let mut used = cells_of(&line.text, room);
    for hint in hints {
        let text = hint.text();
        let need = cells_of(&text, room).saturating_add(3);
        if used.saturating_add(need) > room.width {
            break;
        }
        line.push(Tone::Dim, " · ");
        line.push(Tone::Dim, &text);
        used = used.saturating_add(need);
    }
    line
}

#[cfg(test)]
mod tests;
