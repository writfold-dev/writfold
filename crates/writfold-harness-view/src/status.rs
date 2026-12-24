//! The status box (#560, #949): typed fields in one order, only the keys
//! that act now, one rule for a narrow terminal.
//!
//! ```text
//! ╭─ folder · branch · clean | N changed · ahead N · behind N                 id
//! │  mode · what it asks · model · Using ChatGPT plan · ctx N% ▰▰▱▱▱▱▱▱ · N agents · owes: … · N uncertain calls
//! ╰─ » what it is doing · the keys that act now
//! ```
//!
//! A field the harness does not know is left out. No line wraps. The first
//! drops, in order, until it fits: the session id, ahead and behind, the
//! folder's path (its last name stays), the branch (cut with `…`), the
//! count of changes, the branch; a warning is never dropped. The second
//! drops the meter's cells (`ctx N%` stays), the plan, the agent count, the
//! dim share left, `ctx`, the mode, the effort, then the model is cut, then
//! dropped; `owes`, `uncertain` and a low or used-up share left are never
//! dropped. The third drops whole hints from the
//! right; a hint is never cut in the middle.
mod copy;
mod hints;
mod place;
pub use copy::{Copying, Picked, copy_row};
pub use hints::{hints, whole_request};
pub use place::place;

use crate::markdown::Draw;
use writfold_harness::event::Mode as Asked;
use writfold_harness::event::Tree;

use crate::usage::Mood;
use crate::{
    decide::Deciding,
    layout::{self, Room},
    line::{Line, Tone},
    list,
    picker::{Key, Mode},
};

/// Cells of the context meter.
const METER: usize = 8;

/// The words the provider asks an app to show near the composer while it
/// uses the operator's plan.
const PLAN: &str = "Using ChatGPT plan";

/// How full a window is, in percent, rounded up: it never reads emptier
/// than it is.
pub fn percent(used: u64, window: u64) -> Option<u8> {
    let filled = used.checked_mul(100)?.checked_add(window.checked_sub(1)?)?;
    u8::try_from(filled.checked_div(window)?.min(100)).ok()
}

/// What the box says. Everything is optional: what is not known is
/// not shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Fields {
    pub model: Option<String>,
    /// The effort asked of the model, when it is not the model's own.
    pub effort: Option<String>,
    /// Requests use the operator's ChatGPT plan.
    pub plan: bool,
    /// The session's folder, the home folder written `~`.
    pub folder: Option<String>,
    /// The session works in the home folder itself.
    pub home: bool,
    /// None with a folder: it is not in a repository.
    pub branch: Option<String>,
    pub tree: Tree,
    /// The work folders besides the work tree.
    pub folders: usize,
    /// The mode in force, none yet being auto: the line always names it,
    /// first (#1297).
    pub mode: Option<Asked>,
    /// The context used, in percent.
    pub ctx: Option<u8>,
    pub agents: Option<usize>,
    /// What is left of the session's provider (#1115).
    pub left: Option<crate::usage::Standing>,
    /// What the turn still owes.
    pub owes: Option<String>,
    /// Calls with an intent and no outcome.
    pub uncertain: usize,
    pub session: Option<String>,
}

/// How much of the second line is kept, from everything to the least.
#[derive(Clone, Copy)]
struct Keep {
    agents: bool,
    /// The dim share left; a low one is never dropped.
    left: bool,
    cells: bool,
    ctx: bool,
    /// What the mode asks, in words; its name always stays.
    words: bool,
    plan: bool,
    effort: bool,
    /// How many characters of the model, `None` for all of it.
    model: Option<usize>,
}

const ALL: Keep = Keep {
    agents: true,
    left: true,
    cells: true,
    ctx: true,
    words: true,
    plan: true,
    effort: true,
    model: None,
};

fn cells_of(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// `text` cut to `keep` characters with `…`, or whole.
fn cut(text: &str, keep: Option<usize>) -> String {
    match keep {
        Some(keep) if text.chars().count() > keep => {
            let head: String = text.chars().take(keep).collect();
            format!("{head}…")
        }
        _ => text.to_owned(),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The second line under `keep`: the fields in their order,
/// joined by ` · `.
fn laid(fields: &Fields, keep: Keep, bare: bool) -> Line {
    let mode = fields.mode.unwrap_or(Asked::Auto);
    // A filled mode brings its own cell of padding.
    let filled = matches!(mode, Asked::Flow | Asked::Open);
    let mut line = Line::new(Tone::Faint, if filled { "│ " } else { "│  " });
    let mut first = true;
    let mut sep = |line: &mut Line| {
        if !first {
            line.push(Tone::Faint, " · ");
        }
        first = false;
    };
    sep(&mut line);
    named(&mut line, mode, keep.words, bare);
    if let Some(model) = fields.model.as_ref().filter(|_| keep.model != Some(0)) {
        sep(&mut line);
        line.push(Tone::Accent, &cut(model, keep.model));
        if let Some(effort) = fields.effort.as_ref().filter(|_| keep.effort) {
            sep(&mut line);
            line.push(Tone::Dim, &format!("effort {effort}"));
        }
    }
    if fields.plan && keep.plan {
        sep(&mut line);
        line.push(Tone::Dim, PLAN);
    }
    if let Some(ctx) = fields.ctx.filter(|_| keep.ctx) {
        sep(&mut line);
        line.push(Tone::Dim, &format!("ctx {ctx}%"));
        if keep.cells {
            line.push(Tone::Plain, " ");
            let full = usize::from(ctx.min(100))
                .saturating_mul(METER)
                .div_ceil(100);
            line.push(Tone::Amber, &"▰".repeat(full));
            line.push(Tone::Faint, &"▱".repeat(METER.saturating_sub(full)));
        }
    }
    // Quiet until it is low; then it is never dropped.
    let left = fields.left.as_ref();
    if let Some(left) = left.filter(|left| keep.left || left.mood != Mood::Fine) {
        sep(&mut line);
        let tone = match left.mood {
            Mood::Fine => Tone::Dim,
            Mood::Low => Tone::Warn,
            Mood::Out => Tone::Bad,
        };
        line.push(tone, &left.text);
    }
    if let Some(agents) = fields.agents.filter(|_| keep.agents) {
        sep(&mut line);
        line.push(Tone::Dim, &plural(agents, "agent", "agents"));
    }
    if let Some(owes) = &fields.owes {
        sep(&mut line);
        line.push(Tone::Warn, &format!("owes: {owes}"));
    }
    if fields.uncertain > 0 {
        sep(&mut line);
        let words = plural(fields.uncertain, "uncertain call", "uncertain calls");
        line.push(Tone::Warn, &words);
    }
    line
}

/// The keeps tried in order: each drops more than the one before.
fn keeps(fields: &Fields) -> Vec<Keep> {
    let mut out = vec![ALL];
    let mut keep = ALL;
    keep.cells = false;
    out.push(keep);
    keep.plan = false;
    out.push(keep);
    keep.agents = false;
    out.push(keep);
    keep.words = false;
    out.push(keep);
    keep.ctx = false;
    out.push(keep);
    keep.effort = false;
    out.push(keep);
    let model = fields
        .model
        .as_ref()
        .map_or(0, |model| model.chars().count());
    for chars in (0..model).rev() {
        keep.model = Some(chars);
        out.push(keep);
    }
    keep.left = false;
    out.push(keep);
    out
}

/// The mode's name and, where there is room, what it asks. The words of
/// open are never dropped: they are what it says. A mode that asks less than
/// the default stands on a fill, and in brackets where there is no colour.
fn named(line: &mut Line, mode: Asked, words: bool, bare: bool) {
    let (tone, name, asks) = match mode {
        Asked::Confirm => (Tone::Accent, "confirm", "asks before every change"),
        Asked::Auto => (Tone::Dim, "auto", "asks beyond the work tree"),
        Asked::Flow => (Tone::TabWait, "flow", "asks to leave the sandbox"),
        Asked::Open => (Tone::ModeOpen, "OPEN", "no sandbox · nothing is asked"),
    };
    let said = match words || mode == Asked::Open {
        true => format!("{name} · {asks}"),
        false => name.to_owned(),
    };
    let said = match (mode, bare) {
        (Asked::Flow | Asked::Open, false) => format!(" {said} "),
        (Asked::Flow | Asked::Open, true) => format!("[{said}]"),
        (Asked::Confirm | Asked::Auto, _) => said,
    };
    line.push(tone, &said);
}

/// The box's second line for `room`: never wider than it.
pub fn facts(fields: &Fields, room: Room) -> Line {
    let keeps = keeps(fields);
    // One cell stays free at the right edge.
    let fits = |line: &Line| cells_of(&line.text, room) < room.width;
    let bare = room.draw != Draw::Full;
    (keeps.iter().map(|keep| laid(fields, *keep, bare)))
        .find(fits)
        .unwrap_or_else(|| {
            // Nothing fits (a width of a few cells): cut what is left.
            let least = keeps.last().copied().unwrap_or(ALL);
            layout::fit_line(laid(fields, least, bare), room)
        })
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

/// The third line: `what` the session is doing (in the warning tone while
/// something is owed), then as many whole hints as fit.
pub fn doing(what: &str, owed: bool, hints: &[Hint], room: Room) -> Line {
    let tone = if owed { Tone::Warn } else { Tone::Accent };
    let mut line = Line::new(Tone::Faint, "╰─ ");
    line.push(tone, "» ");
    line.push(tone, what);
    if cells_of(&line.text, room) > room.width {
        return layout::fit_line(line, room);
    }
    with_hints(line, hints, room)
}

/// The pager's last row: `what` it shows, then as many whole hints as fit.
pub fn paged(what: &str, room: Room) -> Line {
    let line = layout::fit_line(Line::new(Tone::Dim, what), room);
    with_hints(line, &hints(Held::Pager), room)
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
