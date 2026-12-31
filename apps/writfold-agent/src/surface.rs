//! The bottom of the live region: a rule, the prompt, a rule and two
//! footer lines, and where the cursor rests. The prompt's text comes from
//! the editor on the input thread ([`crate::edge`]); this side only lays
//! it out, so painting never waits on typing and typing never waits on
//! painting.
//!
//! The prompt wraps at a word ([`cells`]).
use crate::edge::{Input, Page};
use crate::editor::Pastes;
use std::time::Instant;
use writfold_harness_view::cells::{Room, cells};
use writfold_harness_view::{
    drawn,
    layout::places,
    line::{Line, Tone},
    live::Frame,
    picker::Key as PickKey,
};

mod cells;
mod pastes;

/// The most prompt rows shown; a longer prompt scrolls to its cursor.
pub const PROMPT_ROWS: usize = 6;
/// Rows the prompt's frame takes besides the prompt itself: two rules
/// and the status box's three lines.
pub const CHROME_ROWS: usize = 5;

/// What one input asks of the loop, once the surface has taken it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The prompt changed: paint it now.
    Repaint,
    Submit(String),
    Prompt(String),
    TakeBack,
    Interrupt,
    Quit,
    Arm,
    Resized,
    Page(Page),
    Pick(PickKey),
    Menu(writfold_harness_view::slash::Key),
    Rewind(crate::edge::Rewind),
    Login(crate::login::Key),
    Masked(usize),
    Entered(crate::auth::Hidden),
    Box(
        writfold_harness_view::keyboard::Front,
        writfold_harness_view::decide::Key,
    ),
    Screen(crate::edge::ScreenKey),
    Mode,
    /// A press: its column and row, when it was read, and its earliest ms stamp.
    Click((u16, u16), (Instant, u64)),
    Scroll(crate::full::Move),
    Drag {
        column: u16,
        row: u16,
    },
    Release,
    Unpick,
    Copy,
}

/// The prompt as last edited, and the footer's two lines.
#[derive(Debug, Default)]
pub struct Surface {
    draft: String,
    /// Where the draft names picked paths (#1050).
    paths: Vec<(usize, usize)>,
    /// Where its command and its named skills are (#1669).
    acts: Vec<(usize, usize)>,
    cursor: usize,
    /// The draft's folded pastes (#1464).
    pastes: Pastes,
    /// Whether the terminal can paint a fill under a paste's word.
    fill: bool,
    /// Last known terminal height (for short-terminal paste windows, #1465).
    height: usize,
    /// The message of mail being written: it takes the prompt's place, and
    /// the draft to main waits underneath (#1804).
    mail: Option<(String, usize, Pastes)>,
    /// The box's rows: in the prompt's place while it has the keyboard (the
    /// draft waits underneath and comes back, #551), over the prompt while
    /// it waits.
    boxed: Option<Vec<Line>>,
    waits: bool,
    /// The command menu's rows, under the prompt.
    menu: Vec<Line>,
    /// The line of the running turn, above the prompt.
    working: Vec<Line>,
}

impl Surface {
    pub fn new() -> Self {
        Surface::default()
    }

    pub fn set_paths(&mut self, places: Vec<(usize, usize)>) {
        self.paths = places;
    }

    pub fn set_acts(&mut self, places: Vec<(usize, usize)>) {
        self.acts = places;
    }

    pub fn set_fill(&mut self, fill: bool) {
        self.fill = fill;
    }

    pub fn set_height(&mut self, height: usize) {
        self.height = height;
    }

    /// The folded paste block currently under the cursor and its text slice,
    /// for the preview card and `ctrl+o` (#1465).
    pub fn held_paste(&self) -> Option<(crate::editor::Block, &str)> {
        let (draft, pastes) = match &self.mail {
            Some((text, _, pastes)) => (text.as_str(), pastes),
            None => (self.draft.as_str(), &self.pastes),
        };
        let block = pastes.folded.iter().find(|f| f.on)?.block;
        let slice = draft.get(block.from..block.to)?;
        Some((block, slice))
    }

    /// Preview card rows when the cursor is on a folded paste (#1465).
    pub fn paste_card(&self, room: Room, height: usize) -> Vec<Line> {
        let Some((block, slice)) = self.held_paste() else {
            return Vec::new();
        };
        pastes::view::card(block, slice, room, height)
    }

    /// 1-based `(line, total_lines)` when the cursor is inside an unfolded paste (#1465).
    pub fn paste_line(&self) -> Option<(usize, usize)> {
        match &self.mail {
            Some((_, _, pastes)) => pastes.paste_line,
            None => self.pastes.paste_line,
        }
    }

    /// Replace what is typed together with restored folded paste blocks (#1466).
    pub fn load_with_pastes(&mut self, text: &str, pastes: Pastes) {
        self.draft = text.to_owned();
        self.cursor = text.len();
        self.pastes = pastes;
    }

    /// Whether the draft is a prompt whatever it begins with, a paste or a
    /// skill: no list of commands stands under it.
    pub fn begins_as_prompt(&self) -> bool {
        self.pastes.leads
    }

    /// Whether the cursor is on a paste (false) or in an unfolded one.
    pub fn paste_at(&self) -> Option<bool> {
        match &self.mail {
            Some((_, _, pastes)) => pastes.at,
            None => self.pastes.at,
        }
    }

    /// How many paths the draft names.
    pub fn path_count(&self) -> usize {
        self.paths.len()
    }

    /// Whether nothing is typed.
    pub fn draft_empty(&self) -> bool {
        self.draft.is_empty()
    }

    /// Take one input. Edits are applied here; the rest goes to the loop.
    pub fn take(&mut self, input: Input) -> Outcome {
        match input {
            Input::Draft {
                text,
                cursor,
                pastes,
            } => {
                self.cursor = cursor.min(text.len());
                self.draft = text;
                self.pastes = pastes;
                Outcome::Repaint
            }
            Input::Submit(text) => Outcome::Submit(text),
            Input::Prompt(text) => Outcome::Prompt(text),
            // The file list's own, taken before an input gets here.
            Input::File(_) => Outcome::Repaint,
            Input::TakeBack => Outcome::TakeBack,
            Input::Interrupt => Outcome::Interrupt,
            Input::Quit => Outcome::Quit,
            Input::Arm => Outcome::Arm,
            // The loop takes it; no key, and nothing to draw by itself.
            Input::Wake => Outcome::Repaint,
            Input::Resize => Outcome::Resized,
            Input::Page(page) => Outcome::Page(page),
            Input::Pick(key) => Outcome::Pick(key),
            Input::Menu(key) => Outcome::Menu(key),
            Input::Rewind(key) => Outcome::Rewind(key),
            Input::Login(key) => Outcome::Login(key),
            Input::Masked(count) => Outcome::Masked(count),
            Input::Entered(text) => Outcome::Entered(text),
            Input::Box(front, key) => Outcome::Box(front, key),
            Input::Keyboard | Input::Terminal(_) | Input::Wrote { .. } => Outcome::Repaint,
            Input::Screen(key) => Outcome::Screen(key),
            Input::Mode => Outcome::Mode,
            Input::MailDraft {
                text,
                cursor,
                pastes,
            } => {
                self.mail = Some((text.clone(), cursor.min(text.len()), pastes));
                Outcome::Repaint
            }
            Input::Click {
                column,
                row,
                at,
                came_ms,
            } => Outcome::Click((column, row), (at, came_ms)),
            Input::Scroll(by) => Outcome::Scroll(by),
            Input::Drag { column, row } => Outcome::Drag { column, row },
            Input::Release => Outcome::Release,
            Input::Unpick => Outcome::Unpick,
            Input::Copy => Outcome::Copy,
        }
    }

    /// Put a box in the prompt's place, or over the prompt while it `waits`
    /// for the keyboard; or take it away.
    pub fn set_box(&mut self, rows: Option<Vec<Line>>, waits: bool) {
        (self.boxed, self.waits) = (rows, waits);
    }

    /// Whether the box waits, with the prompt under it.
    pub fn waits(&self) -> bool {
        self.boxed.is_some() && self.waits
    }

    /// The rows the prompt and its list take under a box that waits.
    pub fn band(&self, room: Room, to: Option<&str>) -> usize {
        self.prompt(room, &[], to).0.len()
    }

    /// The running turn's rows, or none.
    pub fn set_working(&mut self, rows: Vec<Line>) {
        self.working = rows;
    }

    /// The command menu's rows, or none.
    pub fn set_menu(&mut self, rows: Vec<Line>) {
        self.menu = rows;
    }

    /// Replace what is typed (a prompt brought back to be changed).
    pub fn load(&mut self, text: &str) {
        self.draft = text.to_owned();
        self.cursor = text.len();
        self.pastes = Pastes::default();
    }

    /// What is typed.
    pub fn typed(&self) -> &str {
        &self.draft
    }

    /// The message of mail as written, taken: the prompt is the draft again.
    pub fn take_mail(&mut self) -> Option<String> {
        self.mail.take().map(|(text, _, _)| text)
    }

    /// Add the prompt, the status box (its three lines) and `agents` below
    /// `frame`'s live rows, with the cursor on the prompt. `to` names the
    /// agent a submit goes to while agent rows show.
    pub fn frame(
        &self,
        mut frame: Frame,
        room: Room,
        status: Vec<Line>,
        agents: Vec<Line>,
        to: Option<&str>,
    ) -> Frame {
        let (rows, cursor) = self.chrome(room, status, agents, to);
        let top = frame.live.len();
        frame.fixed = rows.len();
        frame.live.extend(rows);
        // No cursor rests in a box: the keys are its, not the prompt's.
        // Nor on a paste: its word is the mark.
        let prompts = self.boxed.is_none() || self.waits;
        frame.cursor = (prompts && self.paste_at() != Some(false))
            .then_some((top.saturating_add(cursor.0), cursor.1));
        frame
    }

    /// The prompt's rules and rows, the status box and the agent rows, and
    /// where the cursor rests among them: the bottom of every screen.
    pub fn chrome(
        &self,
        room: Room,
        status: Vec<Line>,
        agents: Vec<Line>,
        to: Option<&str>,
    ) -> (Vec<Line>, (usize, usize)) {
        let mut out = self.boxed.clone().unwrap_or_else(|| self.working.clone());
        let mut cursor = (0, 0);
        if self.boxed.is_none() || self.waits {
            let (rows, at) = self.prompt(room, &status, to);
            cursor = (out.len().saturating_add(at.0), at.1);
            out.extend(rows);
        }
        out.extend(status);
        if !agents.is_empty() {
            out.push(Line::new(Tone::Faint, "─".repeat(room.width)));
        }
        out.extend(agents);
        (out, cursor)
    }

    /// The prompt between its rules and the list under it, and the cursor.
    fn prompt(&self, room: Room, status: &[Line], to: Option<&str>) -> (Vec<Line>, (usize, usize)) {
        let (width, measure) = (room.width, room.measure);
        // `❯ To main │ ` while agent rows show; the bare `❯ ` otherwise.
        let rest = match to {
            Some(name) => format!("To {name} │ "),
            None => String::new(),
        };
        let gutter: usize = (2_usize).saturating_add(cells(&rest, measure));
        let inner = width.saturating_sub(gutter);
        let (draft, at, pasted) = match &self.mail {
            Some((text, cursor, pastes)) => (text.as_str(), *cursor, pastes),
            None => (self.draft.as_str(), self.cursor, &self.pastes),
        };
        if let Some(&open_block) = pasted
            .unfolded
            .iter()
            .find(|b| b.from <= at && at <= b.to)
            .or_else(|| pasted.unfolded.first())
        {
            return self.unfolded_prompt_view((draft, at, open_block, pasted), (room, status, to));
        }
        // The rows are of the draft as drawn; the cursor, picked `@paths`, and
        // acting `/commands` are tracked separately so paths paint `Tone::Host`
        // and acting commands/skills paint `Tone::Accent` (#1917).
        let path_marks = if self.mail.is_some() {
            0
        } else {
            self.paths.len().saturating_mul(2)
        };
        let mut asked: Vec<usize> = if self.mail.is_some() {
            vec![at]
        } else {
            std::iter::once(at)
                .chain((self.paths.iter().chain(&self.acts)).flat_map(|&(a, b)| [a, b]))
                .collect()
        };
        // Folded pastes first become their words.
        let room = pastes::Room {
            width,
            inner,
            fill: self.fill,
            measure,
        };
        let composed = pastes::compose(draft, pasted, &asked, room);
        asked.clone_from(&composed.at);
        let places = asked.len();
        asked.extend(composed.words.iter().flat_map(|&(a, b, _)| [a, b]));
        let shown = drawn::prompt(&composed.text, &asked);
        let at = shown.at.first().copied().unwrap_or_default();
        let path_end = (1_usize).saturating_add(path_marks).min(places);
        let paths = pairs(shown.at.get(1..path_end).unwrap_or_default());
        let acts = pairs(shown.at.get(path_end..places).unwrap_or_default());
        let words = pairs(shown.at.get(places..).unwrap_or_default());
        let draft = shown.text.as_str();
        let cells::Rows { rows, caret } = cells::lay(draft, at, inner, measure, &words);
        let (row, column) = caret;
        let skip = row.saturating_add(1).saturating_sub(PROMPT_ROWS);
        let (above, below) = rules(status, width);
        let mut out = vec![above];
        let top = out.len();
        let mut laid = lay_prompt_rows(rows, skip, to, &rest, measure);
        // Mail to an agent brings nothing: its words are not toned.
        if self.mail.is_none() {
            places::tone(&mut laid, draft, &paths, Tone::Host);
            places::tone(&mut laid, draft, &acts, Tone::Accent);
        }
        places::tone(&mut laid, draft, &shown.named, Tone::Warn);
        for (&word, &(_, _, on)) in words.iter().zip(&composed.words) {
            let tone = if on { Tone::TabOpen } else { Tone::TabWait };
            places::tone(&mut laid, draft, &[word], tone);
        }
        // The prompt's rows carry no chrome of their own to the screen.
        out.extend(laid.into_iter().map(|line| Line { chrome: 0, ..line }));
        out.push(below);
        out.extend(self.menu.iter().cloned());
        let cursor = (
            top.saturating_add(row.saturating_sub(skip)),
            column.saturating_add(gutter),
        );
        (out, cursor)
    }
}

#[cfg(test)]
mod tests;

impl Surface {
    fn unfolded_prompt_view(
        &self,
        (draft, at, open_block, pasted): (&str, usize, crate::editor::Block, &Pastes),
        (room, status, to): (Room, &[Line], Option<&str>),
    ) -> (Vec<Line>, (usize, usize)) {
        let height = if self.height == 0 { 30 } else { self.height };
        let (above, below) = rules(status, room.width);
        let mut out = vec![above];
        let top = out.len();
        let (body_rows, caret) = pastes::view::unfolded_prompt(
            draft, at, open_block, pasted, room, self.fill, height, to,
        );
        out.extend(body_rows);
        out.push(below);
        out.extend(self.menu.iter().cloned());
        (out, (top.saturating_add(caret.0), caret.1))
    }
}

fn lay_prompt_rows(
    rows: Vec<String>,
    skip: usize,
    to: Option<&str>,
    rest: &str,
    measure: writfold_harness_view::cells::Measure,
) -> Vec<Line> {
    rows.into_iter()
        .enumerate()
        .skip(skip)
        .take(PROMPT_ROWS)
        .map(|(index, text)| {
            let mut line = Line::new(Tone::Accent, if index == 0 { "❯ " } else { "  " });
            if index == 0
                && let Some(name) = to
            {
                line.push(Tone::Amber, &format!("To {name}"));
                line.push(Tone::Faint, " │ ");
            } else {
                line.push(Tone::Plain, &" ".repeat(cells(rest, measure)));
            }
            line.chrome = line.text.len();
            line.push(Tone::Plain, &text);
            line
        })
        .collect()
}

/// The places two by two: where each piece begins and ends.
fn pairs(places: &[usize]) -> Vec<(usize, usize)> {
    let (pairs, _) = places.as_chunks::<2>();
    pairs.iter().map(|&[from, to]| (from, to)).collect()
}

/// The rules above and below the prompt. In open they are in the warning
/// colour and the upper one names it.
fn rules(status: &[Line], width: usize) -> (Line, Line) {
    let open = (status.iter().flat_map(Line::runs)).any(|(tone, _)| tone == Tone::ModeOpen);
    let tone = if open { Tone::Warn } else { Tone::Faint };
    let rule = Line::new(tone, "─".repeat(width));
    let named = Line::parts(&[
        (Tone::Warn, "──"),
        (Tone::ModeOpen, " OPEN "),
        (Tone::Warn, &"─".repeat(width.saturating_sub(8))),
    ]);
    (if open { named } else { rule.clone() }, rule)
}
