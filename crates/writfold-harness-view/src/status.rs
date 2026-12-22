//! The status box (#560): typed fields in one order, only the keys that
//! act now, one rule for a narrow terminal.
//!
//! ```text
//! ╭─ model · Using ChatGPT plan · branch · auto|confirm · ctx N% ▰▰▱▱▱▱▱▱ · N agents · owes: … · N uncertain calls   id
//! ╰─ » what it is doing · the keys that act now
//! ```
//!
//! A field the harness does not know is left out. Neither line wraps. The
//! first line drops, in order, until it fits: the session id, the agent
//! count, the meter's cells (`ctx N%` stays), the branch (cut with `…`,
//! then dropped), `ctx`, the mode, the plan, then the model is cut, then dropped. `owes` and
//! `uncertain` are never dropped. The second line drops whole hints from
//! the right; a hint is never cut in the middle.
use crate::{
    decide::Deciding,
    layout::{self, Room},
    line::{Line, Tone},
    list,
    picker::{Key, Mode},
};

/// Cells of the context meter.
const METER: usize = 8;

/// The words OpenAI asks an app to show near the composer while it uses
/// the operator's plan.
const PLAN: &str = "Using ChatGPT plan";

/// How full a window is, in percent, rounded up: it never reads emptier
/// than it is.
pub fn percent(used: u64, window: u64) -> Option<u8> {
    let filled = used.checked_mul(100)?.checked_add(window.checked_sub(1)?)?;
    u8::try_from(filled.checked_div(window)?.min(100)).ok()
}

/// What the first line says. Everything is optional: what is not known is
/// not shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Fields {
    pub model: Option<String>,
    /// Requests use the operator's ChatGPT plan.
    pub plan: bool,
    pub branch: Option<String>,
    /// Confirm mode is on; otherwise the line says `auto` (#550).
    pub confirm: bool,
    /// The context used, in percent.
    pub ctx: Option<u8>,
    pub agents: Option<usize>,
    /// What the turn still owes.
    pub owes: Option<String>,
    /// Calls with an intent and no outcome.
    pub uncertain: usize,
    pub session: Option<String>,
}

/// How much of the first line is kept, from everything to the least.
#[derive(Clone, Copy)]
struct Keep {
    session: bool,
    agents: bool,
    cells: bool,
    /// How many characters of the branch, `None` for all of it.
    branch: Option<usize>,
    ctx: bool,
    confirm: bool,
    plan: bool,
    /// How many characters of the model, `None` for all of it.
    model: Option<usize>,
}

const ALL: Keep = Keep {
    session: true,
    agents: true,
    cells: true,
    branch: None,
    ctx: true,
    confirm: true,
    plan: true,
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

/// The left of the first line under `keep`: the fields in their order,
/// joined by ` · `.
fn left(fields: &Fields, keep: Keep) -> Line {
    let mut line = Line::new(Tone::Faint, "╭─ ");
    let mut first = true;
    let mut sep = |line: &mut Line| {
        if !first {
            line.push(Tone::Faint, " · ");
        }
        first = false;
    };
    if let Some(model) = fields.model.as_ref().filter(|_| keep.model != Some(0)) {
        sep(&mut line);
        line.push(Tone::Accent, &cut(model, keep.model));
    }
    if fields.plan && keep.plan {
        sep(&mut line);
        line.push(Tone::Dim, PLAN);
    }
    if let Some(branch) = fields.branch.as_ref().filter(|_| keep.branch != Some(0)) {
        sep(&mut line);
        line.push(Tone::Dim, &cut(branch, keep.branch));
    }
    if keep.confirm {
        sep(&mut line);
        match fields.confirm {
            true => line.push(Tone::Accent, "confirm"),
            false => line.push(Tone::Dim, "auto"),
        };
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
    keep.session = false;
    out.push(keep);
    keep.agents = false;
    out.push(keep);
    keep.cells = false;
    out.push(keep);
    let branch = fields
        .branch
        .as_ref()
        .map_or(0, |branch| branch.chars().count());
    for chars in (0..branch).rev() {
        keep.branch = Some(chars);
        out.push(keep);
    }
    keep.ctx = false;
    out.push(keep);
    keep.confirm = false;
    out.push(keep);
    keep.plan = false;
    out.push(keep);
    let model = fields
        .model
        .as_ref()
        .map_or(0, |model| model.chars().count());
    for chars in (0..model).rev() {
        keep.model = Some(chars);
        out.push(keep);
    }
    out
}

/// The status box's first line for `room`: never wider than it.
pub fn first(fields: &Fields, room: Room) -> Line {
    let mut fitted = None;
    for keep in keeps(fields) {
        let mut line = left(fields, keep);
        let used = cells_of(&line.text, room);
        let id = fields.session.as_ref().filter(|_| keep.session);
        let tail = id.map_or(0, |id| cells_of(id, room).saturating_add(2));
        if used.saturating_add(tail) <= room.width {
            if let Some(id) = id {
                let gap = room
                    .width
                    .saturating_sub(used)
                    .saturating_sub(cells_of(id, room));
                line.push(Tone::Plain, &" ".repeat(gap));
                line.push(Tone::Faint, id);
            }
            fitted = Some(line);
            break;
        }
    }
    // Nothing fits (a width of a few cells): cut what is left.
    fitted.unwrap_or_else(|| {
        layout::fit_line(
            left(fields, keeps(fields).last().copied().unwrap_or(ALL)),
            room,
        )
    })
}

/// A key a hint names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressed {
    /// Esc at the prompt: interrupt what runs.
    Interrupt,
    /// Shift+Tab: switch between auto and confirm.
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
        format!("{} {}", self.keys, self.does)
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
    /// The rewind list shows.
    Rewind,
    /// The prompt's editor: keys only `/help` names.
    Editing,
    /// The pager.
    Pager,
}

const fn hint(pressed: &'static [Pressed], keys: &'static str, does: &'static str) -> Hint {
    Hint {
        pressed,
        keys,
        does,
    }
}

/// The keys that act in this state, and only those.
pub fn hints(held: Held) -> Vec<Hint> {
    match held {
        Held::Prompt { working, rows } => {
            let mut out = Vec::new();
            if rows {
                out.push(hint(&[Pressed::Pick(Key::Down)], "↓", "agents"));
                out.push(hint(&[Pressed::Pick(Key::Jump)], "ctrl+t", "child"));
            }
            if working {
                out.push(hint(&[Pressed::Interrupt], "esc", "interrupt"));
            } else {
                out.push(hint(&[Pressed::Interrupt], "esc esc", "rewind"));
            }
            out.push(hint(&[Pressed::Output], "ctrl+o", "output"));
            out.push(hint(&[Pressed::Clear], "ctrl+c", "clear, twice to exit"));
            out.push(hint(&[Pressed::Mode], "shift+tab", "mode"));
            out
        }
        Held::List => vec![
            hint(
                &[Pressed::Pick(Key::Up), Pressed::Pick(Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Pick(Key::Enter)], "enter", "open"),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc", "back"),
        ],
        Held::Confirm => vec![
            hint(&[Pressed::Confirm], "y", "stop"),
            hint(&[Pressed::Decline], "any other key", "keeps it"),
        ],
        Held::Mail => vec![
            hint(&[Pressed::Pick(Key::Send)], "enter", "send"),
            hint(
                &[Pressed::Pick(Key::Cancel)],
                "esc",
                "cancel: the draft to main comes back",
            ),
        ],
        Held::Decide(boxed) => decide(boxed),
        Held::Menu | Held::Rewind | Held::Editing | Held::Pager => screens(held),
        Held::Open => vec![
            hint(&[Pressed::Scroll], "↑↓", "scroll"),
            hint(&[Pressed::Pick(Key::Tab)], "tab", "next agent"),
            hint(&[Pressed::Pick(Key::Jump)], "ctrl+t", "next child"),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc", "back"),
        ],
    }
}

/// The keys of a box, as this box has them.
fn decide(boxed: Deciding) -> Vec<Hint> {
    const PRESS: &[Pressed] = &[Pressed::Choose];
    let leave = hint(PRESS, "esc", if boxed.question { "dismiss" } else { "no" });
    if boxed.typing {
        return vec![
            hint(PRESS, "enter", "send"),
            hint(PRESS, "↑", "back"),
            leave,
        ];
    }
    let digits = match boxed.rows {
        0 | 1 => "1",
        2 => "1-2",
        3 => "1-3",
        4 => "1-4",
        5 => "1-5",
        6 => "1-6",
        7 => "1-7",
        8 => "1-8",
        _ => "1-9",
    };
    let mut out = vec![
        hint(PRESS, "↑↓", "move"),
        hint(PRESS, "enter", "confirm"),
        hint(PRESS, digits, "choose"),
    ];
    if boxed.words {
        out.push(hint(PRESS, "[", "fewer"));
        out.push(hint(PRESS, "]", "more words"));
    }
    if !boxed.question {
        out.push(hint(PRESS, "y", "yes"));
        out.push(hint(PRESS, "n", "no"));
    }
    out.push(leave);
    out
}

/// The keys of the lists, the editor and the pager.
fn screens(held: Held) -> Vec<Hint> {
    match held {
        Held::Menu => vec![
            hint(
                &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Menu(list::Key::Enter)], "enter", "run"),
            hint(&[Pressed::Complete], "tab", "complete"),
            hint(&[Pressed::Close], "esc", "close"),
        ],
        Held::Rewind => vec![
            hint(
                &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
                "↑↓",
                "move",
            ),
            hint(
                &[
                    Pressed::Menu(list::Key::PageUp),
                    Pressed::Menu(list::Key::PageDown),
                ],
                "pgup pgdn",
                "a page",
            ),
            hint(
                &[Pressed::Menu(list::Key::Enter)],
                "enter",
                "edit from there",
            ),
            hint(&[Pressed::Close], "esc", "close"),
        ],
        Held::Editing => vec![
            hint(&[Pressed::Newline], "alt+enter", "a new line"),
            hint(
                &[Pressed::Recall],
                "↑",
                "the last prompt, when nothing is typed",
            ),
        ],
        Held::Pager => vec![
            hint(&[Pressed::Close], "esc, q or ctrl+o", "closes"),
            hint(&[Pressed::Scroll], "↑↓ j k", "scroll"),
            hint(&[Pressed::Page], "pgup pgdn", "a page"),
            hint(&[Pressed::Ends], "g G", "the top, the end"),
        ],
        Held::Prompt { .. }
        | Held::List
        | Held::Open
        | Held::Confirm
        | Held::Mail
        | Held::Decide(_) => Vec::new(),
    }
}

/// The picker mode a held state is.
pub fn mode_of(held: Held) -> Mode {
    match held {
        Held::Prompt { .. }
        | Held::Decide(_)
        | Held::Menu
        | Held::Rewind
        | Held::Editing
        | Held::Pager => Mode::Off,
        Held::List | Held::Confirm | Held::Mail => Mode::List,
        Held::Open => Mode::Open,
    }
}

/// The second line: `what` the session is doing (in the warning tone while
/// something is owed), then as many whole hints as fit.
pub fn second(what: &str, owed: bool, hints: &[Hint], room: Room) -> Line {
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
