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
use writfold_harness_view::{
    drawn,
    layout::{Room, places},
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
    Box(writfold_harness_view::decide::Key),
    Screen(crate::edge::ScreenKey),
    Mode,
    /// A press: its column and row, and when the input thread read it.
    Click((u16, u16, Instant)),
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
    cursor: usize,
    /// The draft's folded pastes (#1464).
    pastes: Pastes,
    /// Whether the terminal can paint a fill under a paste's word.
    fill: bool,
    /// The line of mail being written: it takes the prompt's place, and
    /// the draft to main waits underneath.
    mail: Option<(String, usize)>,
    /// The decision box's rows, in the prompt's place while one is open;
    /// the draft waits underneath and comes back (#551).
    boxed: Option<Vec<Line>>,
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

    pub fn set_pastes(&mut self, pastes: Pastes) {
        self.pastes = pastes;
    }

    pub fn set_fill(&mut self, fill: bool) {
        self.fill = fill;
    }

    /// Whether the draft begins with a folded paste.
    pub fn begins_with_paste(&self) -> bool {
        (self.pastes.folded.first()).is_some_and(|folded| folded.block.from == 0)
    }

    /// Whether the cursor is on a paste (false) or in an unfolded one.
    pub fn paste_at(&self) -> Option<bool> {
        self.pastes.at.filter(|_| self.mail.is_none())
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
            Input::Draft { text, cursor } => {
                self.cursor = cursor.min(text.len());
                self.draft = text;
                // The pastes of the draft follow it, where it has any.
                self.pastes = Pastes::default();
                Outcome::Repaint
            }
            Input::Submit(text) => Outcome::Submit(text),
            // The file list's own, taken before an input gets here.
            Input::File(_) => Outcome::Repaint,
            Input::TakeBack => Outcome::TakeBack,
            Input::Interrupt => Outcome::Interrupt,
            Input::Quit => Outcome::Quit,
            Input::Arm => Outcome::Arm,
            Input::Resize => Outcome::Resized,
            Input::Page(page) => Outcome::Page(page),
            Input::Pick(key) => Outcome::Pick(key),
            Input::Menu(key) => Outcome::Menu(key),
            Input::Rewind(key) => Outcome::Rewind(key),
            Input::Login(key) => Outcome::Login(key),
            Input::Masked(count) => Outcome::Masked(count),
            Input::Entered(text) => Outcome::Entered(text),
            Input::Box(key) => Outcome::Box(key),
            Input::Screen(key) => Outcome::Screen(key),
            Input::Mode => Outcome::Mode,
            Input::MailDraft { text, cursor } => {
                self.mail = Some((text.clone(), cursor.min(text.len())));
                Outcome::Repaint
            }
            Input::Click { column, row, at } => Outcome::Click((column, row, at)),
            Input::Scroll(by) => Outcome::Scroll(by),
            Input::Drag { column, row } => Outcome::Drag { column, row },
            Input::Release => Outcome::Release,
            Input::Unpick => Outcome::Unpick,
            Input::Copy => Outcome::Copy,
        }
    }

    /// Put the decision box in the prompt's place, or take it away.
    pub fn set_box(&mut self, rows: Option<Vec<Line>>) {
        self.boxed = rows;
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

    /// The line of mail as written, taken: the prompt is the draft again.
    pub fn take_mail(&mut self) -> Option<String> {
        self.mail.take().map(|(text, _)| text)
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
        frame.cursor = (self.boxed.is_none() && self.paste_at() != Some(false))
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
        if let Some(boxed) = &self.boxed {
            let mut out = boxed.clone();
            out.extend(status);
            out.extend(agents);
            return (out, (0, 0));
        }
        let (width, measure) = (room.width, room.measure);
        // `❯ To main │ ` while agent rows show; the bare `❯ ` otherwise.
        let (lead, rest) = match to {
            Some(name) => (format!("To {name} │ "), format!("To {name} │ ")),
            None => (String::new(), String::new()),
        };
        let gutter: usize = (2_usize).saturating_add(rest.chars().map(measure).sum());
        let inner = width.saturating_sub(gutter);
        let (draft, at) = match &self.mail {
            Some((text, cursor)) => (text.as_str(), *cursor),
            None => (self.draft.as_str(), self.cursor),
        };
        // The rows are of the draft as drawn; the cursor and the paths are
        // at their places in that.
        let mut asked: Vec<usize> = std::iter::once(at)
            .chain(self.paths.iter().flat_map(|&(a, b)| [a, b]))
            .collect();
        // Folded pastes first become their words.
        let none = Pastes::default();
        let pasted = if self.mail.is_none() {
            &self.pastes
        } else {
            &none
        };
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
        let pairs = |places: &[usize]| -> Vec<(usize, usize)> {
            let (pairs, _) = places.as_chunks::<2>();
            pairs.iter().map(|&[from, to]| (from, to)).collect()
        };
        let paths = pairs(shown.at.get(1..places).unwrap_or_default());
        let words = pairs(shown.at.get(places..).unwrap_or_default());
        let draft = shown.text.as_str();
        let cells::Rows { rows, caret } = cells::lay(draft, at, inner, measure, &words);
        let (row, column) = caret;
        let skip = row.saturating_add(1).saturating_sub(PROMPT_ROWS);
        // In open the prompt's frame is in the warning colour and names it.
        let open = (status.iter().flat_map(Line::runs)).any(|(tone, _)| tone == Tone::ModeOpen);
        let tone = if open { Tone::Warn } else { Tone::Faint };
        let rule = Line::new(tone, "─".repeat(width));
        let mut out = self.working.clone();
        out.push(match open {
            true => Line::parts(&[
                (Tone::Warn, "──"),
                (Tone::ModeOpen, " OPEN "),
                (Tone::Warn, &"─".repeat(width.saturating_sub(8))),
            ]),
            false => rule.clone(),
        });
        let top = out.len();
        let mut laid = Vec::new();
        for (index, text) in rows.into_iter().enumerate().skip(skip).take(PROMPT_ROWS) {
            let mut line = Line::new(Tone::Accent, if index == 0 { "❯ " } else { "  " });
            if index == 0 && !lead.is_empty() {
                line.push(Tone::Dim, &lead);
            } else {
                line.push(Tone::Plain, &" ".repeat(rest.chars().map(measure).sum()));
            }
            line.chrome = line.text.len();
            line.push(Tone::Plain, &text);
            laid.push(line);
        }
        // Mail to an agent brings nothing: its words are not toned.
        if self.mail.is_none() {
            places::tone(&mut laid, draft, &paths, Tone::Host);
        }
        places::tone(&mut laid, draft, &shown.named, Tone::Warn);
        for (&word, &(_, _, on)) in words.iter().zip(&composed.words) {
            let tone = if on { Tone::TabOpen } else { Tone::TabWait };
            places::tone(&mut laid, draft, &[word], tone);
        }
        // The prompt's rows carry no chrome of their own to the screen.
        out.extend(laid.into_iter().map(|line| Line { chrome: 0, ..line }));
        out.push(rule);
        out.extend(self.menu.iter().cloned());
        out.extend(status);
        out.extend(agents);
        let cursor = (
            top.saturating_add(row.saturating_sub(skip)),
            column.saturating_add(gutter),
        );
        (out, cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness_view::status::{self, Fields, Held};

    fn wide(letter: char) -> usize {
        if letter == '界' { 2 } else { 1 }
    }

    fn room(width: usize) -> Room {
        Room {
            draw: writfold_harness_view::markdown::Draw::Full,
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
                "❯ /approvals           the approvals given, with their digests",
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
            assert!(line.text.chars().map(wide).sum::<usize>() <= 20, "{line:?}");
        }
    }

    #[test]
    fn the_footer_never_wraps() {
        let frame = typed("", 0).frame(Frame::default(), room(20), bar(20), Vec::new(), None);
        for line in &frame.live {
            assert!(line.text.chars().map(wide).sum::<usize>() <= 20, "{line:?}");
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
                .is_some_and(|l| l.text.starts_with("  esc esc rewind"))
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
        assert!(footer.is_some_and(|l| l.text.starts_with("  esc esc rewind")));
    }
}
