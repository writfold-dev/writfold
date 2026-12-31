//! The status line (#560, #949, #1380): three rows under the prompt in three
//! columns. Left where the session is, in the middle how it runs, right what
//! is left of the plan and of the context; on the last row the keys that act
//! now and one place for news.
//!
//! ```text
//!   ~/src/harbor                               AUTO     asks beyond the work tree       WK   38%  ▪▪▪▪▫▫▫▫▫▫
//!   fix/timeout-default  2Δ                    gpt-6.3-astra  medium                    CTX  74%  ▪▪▪▪▪▪▪▫▫▫
//!   ESC×2 rewind   S-TAB mode   ^O pager                                                Using ChatGPT plan
//! ```
//!
//! What is shown depends on the width alone, never on a value, so that a
//! value that changes moves nothing. The arithmetic is [`cells`]'s; the
//! widths and the order of the news are in `docs/design/statusline.md`.
pub mod cells;
mod copy;
mod goal;
mod hints;
mod keys;
mod mode;
mod news;
pub use goal::{Stepped, goal_rows};
mod place;
mod presence;
mod row;
mod screen;
mod share;
use crate::cells::Room;
pub use cells::{Columns, Form, Level, columns, form, left, level};
pub use copy::{Copying, Picked, copy_row};
pub use hints::{help_only, hints, whole_request};
pub use news::{News, OpenRows, Pay, Size};
pub use place::Place;
pub use presence::StatusWord;
pub use screen::{box_row, screen_row};
pub use share::Share;

use crate::{
    decide::Deciding,
    line::Line,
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
    /// In open, commands stay in the sandbox all the same.
    pub open_kept: bool,
    pub model: Option<String>,
    /// The effort asked of the model, when it is not the model's own.
    pub effort: Option<String>,
    /// The effort the model takes of itself, where the provider said it.
    pub own: Option<String>,
    /// What is left of the session's provider (#1115).
    pub plan: Option<Share>,
    /// What is left before the context is cut.
    pub context: Option<Share>,
    pub news: News,
    /// The words of the open goal, which has a row of its own (#1600).
    pub goal: Option<String>,
    /// What is left of the open goal's request allowance (#1602).
    pub goal_share: Option<Share>,
    /// Where the run's plan is: in the goal's row, or a row like it (#1654).
    pub step: Option<Stepped>,
    /// Canonical 5-word presence + phrase on row 3 when a goal or background
    /// task is active (#950, #1604). `None` on a plain session.
    pub presence: Option<StatusWord>,
    /// Terminal answered `CSI ? u` so `shift+enter` is distinct from Enter (#1803).
    pub shift_enter: bool,
}

impl Default for Fields {
    fn default() -> Self {
        Fields {
            place: Place::default(),
            mode: Asked::Auto,
            network: false,
            open_kept: false,
            model: None,
            effort: None,
            own: None,
            plan: None,
            context: None,
            news: News::default(),
            goal: None,
            goal_share: None,
            step: None,
            presence: None,
            shift_enter: false,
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
        let said = (fields.mode, fields.network, fields.open_kept);
        mode::words(&mut first, said, columns);
    }
    if let Some(model) = &fields.model {
        let effort = mode::Effort::of(fields.effort.as_deref(), fields.own.as_deref());
        let said = (model.as_str(), effort);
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
        for (tone, text) in copy_row(copy, ("  ", None), inside).runs() {
            row.push(tone, text);
        }
        return row;
    }
    if let Some(asked) = asked.filter(|_| held == Held::Confirm) {
        keys::question(&mut row, asked, &hints(held), columns, room);
        return row;
    }
    let prompt_like = matches!(held, Held::Prompt { .. });
    let inline = fields
        .presence
        .as_ref()
        .and_then(|sw| presence::inline_slot(columns, prompt_like).map(|slot| (sw, slot)));
    let keys = acting(fields, held);
    let keys_end = match inline {
        Some((_, (start, _))) => start.saturating_sub(2).min(columns.keys_end()),
        None => columns.keys_end(),
    };
    let at = (cells::LEFT, keys_end);
    keys::draw(&mut row, &keys, leave(held), at, room);
    if let Some((sw, slot)) = inline {
        presence::draw_at(&mut row, sw, slot, room);
    }
    told(&mut row, fields, columns, room, inline.is_some());
    row
}

/// The keys that leave first where `held`'s do not all fit.
fn leave(held: Held) -> &'static [Pressed] {
    match () {
        () if matches!(held, Held::Prompt { .. }) => &keys::PROMPT,
        () => &[],
    }
}

/// The keys that act now.
fn acting(fields: &Fields, held: Held) -> Vec<Hint> {
    let mut out = if matches!(fields.news.copy, Some(Copying::Selecting(_))) {
        vec![hints::drop_it()]
    } else if matches!(held, Held::Decide(_)) {
        // A box says its own keys on its own last row.
        vec![whole_request()]
    } else {
        hints(held)
    };
    if fields.shift_enter {
        for h in &mut out {
            if h.pressed.contains(&Pressed::Newline) {
                h.keys = "S-ENTER";
            }
        }
    }
    out
}

/// The entry that stands in the place for news.
fn told(row: &mut Row, fields: &Fields, columns: Columns, room: Room, placed_inline: bool) {
    let besides = news::Besides {
        mode: fields.mode,
        network: fields.network,
        open_kept: fields.open_kept,
        shares: [fields.plan.as_ref(), fields.context.as_ref()],
        presence: (!placed_inline)
            .then_some(fields.presence.as_ref())
            .flatten(),
    };
    let entry = news::entry(&fields.news, &besides, columns, room);
    if !entry.is_empty() {
        row.to(columns.right);
        for (tone, text) in entry {
            row.push(tone, &text);
        }
    }
}

/// The one row of a short terminal: the mode, the keys and the place for
/// news.
fn single(fields: &Fields, held: Held, asked: Option<&str>, columns: Columns, room: Room) -> Row {
    // A stop's question and a copy that failed have the row to themselves.
    let alone = asked.is_some() && held == Held::Confirm;
    if alone || matches!(fields.news.copy, Some(Copying::Failed(_))) {
        return last(fields, held, asked, columns, room);
    }
    let mut row = Row::new(room);
    mode::name(&mut row, fields.mode, columns, room);
    let at = cells::LEFT.saturating_add(cells::MODE);
    let inline = fields
        .presence
        .as_ref()
        .and_then(|sw| presence::inline_slot(columns, true).map(|slot| (sw, slot)));
    let keys_end = match inline {
        Some((_, (start, _))) => start.saturating_sub(2).min(columns.keys_end()),
        None => columns.keys_end(),
    };
    // Keys show only where they have a first key's slot.
    if keys_end.saturating_sub(at) >= cells::ESC {
        let keys = acting(fields, held);
        keys::draw(&mut row, &keys, leave(held), (at, keys_end), room);
    }
    if let Some((sw, slot)) = inline {
        presence::draw_at(&mut row, sw, slot, room);
    }
    told(&mut row, fields, columns, room, inline.is_some());
    row
}

/// The rows for a terminal of `room`'s width and `height` rows: three, or
/// one where it is short. None is wider than `room.width` (#1799).
/// `held` names who has the keys.
pub fn lines(
    fields: &Fields,
    held: Held,
    asked: Option<&str>,
    room: Room,
    height: usize,
) -> Vec<Line> {
    let columns = columns(room.width, height);
    let inside = room.width;
    let mut rows = if columns.form == cells::Form::Row {
        vec![single(fields, held, asked, columns, room)]
    } else {
        let [first, second] = above(fields, columns, room);
        vec![first, second, last(fields, held, asked, columns, room)]
    };
    // The goal's row stands over the three, which stay where they were.
    if let Some(row) = goal::row(fields, columns, room, height) {
        rows.insert(0, row);
    }
    let out: Vec<Line> = rows.into_iter().map(|row| row.done(inside)).collect();
    crate::cells::assert_frame(&out, room, &crate::cells::Declared::default());
    out
}

/// The rows the line has in a terminal `height` rows tall.
pub fn rows(height: usize) -> usize {
    if height < cells::SHORT { 1 } else { 3 }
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
    /// Backspace on a paste.
    Remove,
    /// PgUp or PgDn in the pager.
    Page,
    /// `g` or `G` in the pager.
    Ends,
    /// `[` / `]` or `Alt+↑↓`: jump to previous / next prompt (#1908).
    JumpPrompt,
    /// `/` in the pager: search the transcript (#1802).
    Search,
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
    /// A message of mail is being written for an agent (#1804).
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
    /// The cursor is on a paste, or `open`: in an unfolded one (#1464).
    Paste {
        open: bool,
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
    /// The `/mode` screen.
    Modes,
    /// The `/show-plan` screen (#1654).
    Plan,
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
        | Held::Paste { .. }
        | Held::Editing
        | Held::Pager
        | Held::Usage
        | Held::Modes
        | Held::Plan => Mode::Off,
        Held::List | Held::Confirm | Held::Mail => Mode::List,
        Held::Open => Mode::Open,
    }
}

#[cfg(test)]
mod tests;
