//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{Input, Page, pick::Shared};
use crate::inline::Inline;
use crate::surface::{CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use crate::{look::Sheet, pager::Pager};
use std::io::{self, Write};
use std::sync::Arc;
use writfold_harness::id::AgentId;
use writfold_harness_view::markdown::Draw;
use writfold_harness_view::picker::{Mode, Picker};
use writfold_harness_view::slash;
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    declared::Declared,
    layout::{Measure, Room},
    list::List,
    live::Composer,
    models::Models,
    rows as agent_rows,
    scene::Scene,
    sessions::Sessions,
    status::Fields,
    working::Turn,
};

mod agents;
mod boxed;
mod menu;
mod pointer;
mod request;
mod review;
mod rewind;
mod screens;
mod sent;
mod sign_in;
mod status_box;
mod step;
mod turn;
mod usage;

pub use step::Step;

/// How many transcript rows the live region may take above the prompt.
pub const LIVE_ROWS: usize = 12;

/// And on the full screen, where the open block scrolls with the rest.
const FULL_ROWS: usize = 4_000;

/// The terminal's size as the loop last saw it.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub width: usize,
    pub height: usize,
}

pub struct Present {
    pub surface: Surface,
    pub composer: Composer,
    pub clock: FrameClock,
    pager: Option<Pager>,
    /// When the pager last painted, and whether a key asked it to again.
    /// A stream repaints the pager at most every [`PAGER_MS`]: the whole
    /// transcript is laid out for it, so it does not follow at 60 frames.
    paged_at: Option<u64>,
    page_key: bool,
    measure: Measure,
    /// The time now, for what ends at a stated time (#885).
    now: fn() -> u64,
    /// How the model's markdown is drawn here (#910).
    pub draw: Draw,
    /// What the status box's first line says that does not change.
    fields: Fields,
    picker: Picker,
    /// A first Ctrl+C waits for the second: the status line says so.
    armed: bool,
    /// Which agent each agent row of the last frame is, from the first.
    hits: Vec<Option<AgentId>>,
    /// Rows the chrome takes below an opened agent's transcript.
    open_chrome: usize,
    /// Whether mouse reporting is on: only while agent rows show.
    mouse: bool,
    /// What the input thread is told about the picker.
    pub shared: Arc<Shared>,
    /// The decision box of the request in front (#551).
    ask: boxed::Asking,
    /// The command menu (`/`) and the note a refused command leaves.
    menu: slash::Menu,
    /// The rewind list is open, on this prompt (#454).
    rewind: Option<List>,
    login: Option<sign_in::Open>,
    note: Option<String>,
    /// The model the list asks about before allowing it (#1010), and whether
    /// the operator's file has a `children` list at all.
    asking: Option<String>,
    listed_children: bool,
    /// The context size at which a cut is asked for; zero for never (#560).
    pub cut_at: u64,
    /// The models `/model` lists, and the one a new session uses (#848).
    pub models: Models,
    /// The earlier sessions `/resume` lists (#849).
    pub sessions: Sessions,
    /// The report drafts `/reports` lists, and the one in its box (#890).
    pub drafts: writfold_harness_view::drafts::Drafts,
    review: Option<writfold_harness_view::review_box::Review>,
    /// What `/skills` and `/agents` list (#851).
    pub declared: Declared,
    /// Enter put this in the prompt: the empty draft that follows from the
    /// input thread is not the operator's.
    filled: Option<String>,
    /// What the pager shows.
    showing: Showing,
    /// The text it shows, if that is what it is.
    reading: Option<Sheet>,
    /// The turn that runs, and how many ran before it (#874).
    turn: Option<Turn>,
    turns: usize,
    sent: sent::Sent,
    /// The presses, the copy under way and what it said.
    hand: pointer::Hand,
    /// The size the full screen was last painted for.
    laid: (usize, usize),
    /// How the terminal is used.
    pub how: crate::roots::Screen,
    /// The `/usage` screen, while it is open (#961).
    usage: Option<usage::Open>,
    /// Requests carry an API key.
    keyed: bool,
    record: crate::usage::Record,
    /// What is left on a plan is asked through this (#1114).
    codex: crate::usage::codex::Codex,
    /// The signed-in ChatGPT account's address.
    own: Option<String>,
    /// The answers of Codex already painted.
    heard_left: u64,
}

/// What the pager shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Showing {
    Transcript,
    /// The request in front, whole.
    Request,
    /// `/help`.
    Help,
    /// The text in `reading`: a definition, `/diff`, `/kb`.
    Text,
}

/// The least time between two pager frames caused by streams.
const PAGER_MS: u64 = 250;

impl Present {
    pub fn new(fields: Fields, measure: Measure) -> Self {
        Present {
            surface: Surface::new(),
            fields,
            composer: Composer::default(),
            clock: FrameClock::new(FRAME_INTERVAL_MS),
            pager: None,
            paged_at: None,
            page_key: false,
            measure,
            now: crate::auth::now,
            draw: Draw::Full,
            picker: Picker::default(),
            armed: false,
            hits: Vec::new(),
            open_chrome: 0,
            mouse: false,
            shared: Arc::default(),
            ask: boxed::Asking::default(),
            menu: slash::Menu::default(),
            rewind: None,
            login: None,
            note: None,
            asking: None,
            listed_children: false,
            cut_at: 0,
            models: Models::default(),
            sessions: Sessions::default(),
            drafts: Default::default(),
            review: None,
            declared: Declared::default(),
            filled: None,
            showing: Showing::Transcript,
            reading: None,
            turn: None,
            sent: sent::Sent::default(),
            turns: 0,
            hand: pointer::Hand::default(),
            laid: (0, 0),
            how: crate::roots::Screen::default(),
            usage: None,
            keyed: false,
            record: Default::default(),
            codex: Default::default(),
            own: None,
            heard_left: 0,
        }
    }

    /// The presenter of the session that follows this one in the same
    /// terminal: nothing is kept but what the input thread shares.
    pub fn next<W: Write>(&mut self, fields: Fields, screen: &mut Inline<W>) -> io::Result<Self> {
        self.mouse(false, screen)?;
        if let Some(full) = screen.full.as_mut() {
            full.forget();
        }
        let shared = self.shared.clone();
        Ok(Present {
            shared,
            how: self.how,
            draw: self.draw,
            ..Present::new(fields, self.measure)
        })
    }

    /// Take one input; edits and the pager are handled here.
    pub fn input<W: Write>(
        &mut self,
        input: Input,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        self.clock.mark(Cause::Input);
        self.page_key = true;
        self.armed = false;
        self.ask.last_input = self.ask.now;
        self.ask.typing |= matches!(input, Input::Draft { .. } | Input::Submit(_));
        if let Input::Draft { text, .. } = &input {
            // The models open: what is left stands beside their provider.
            let word = writfold_harness_view::models::WORD;
            if text.starts_with(word) && !self.surface.typed().starts_with(word) {
                self.ask_left();
            }
            self.menu.typed();
            // The empty draft after Enter must not wipe what Enter said.
            if !text.is_empty() {
                self.note = None;
                self.asking = None;
            }
        }
        if let Some(text) = self.filled.take()
            && matches!(&input, Input::Draft { text, .. } if text.is_empty())
        {
            self.surface.load(&text);
            return Ok(Step::Continue);
        }
        let outcome = self.surface.take(input);
        self.typed(&outcome, screen);
        match outcome.clone() {
            Outcome::Box(key) if self.reviewing(scene) => Ok(self.review_key(&key)),
            Outcome::Box(key) => Ok(self.decide_key(key, scene)),
            Outcome::Menu(key) => {
                let step = self.menu_key(key, scene);
                self.answered_here(step, screen, size)
            }
            Outcome::Rewind(key) => Ok(self.rewind_key(key, scene)),
            Outcome::Login(..) | Outcome::Masked(..) | Outcome::Entered(..) => {
                Ok(self.login_input(&outcome, scene))
            }
            Outcome::Mode => Ok(Step::Mode(scene.mode_to_switch_to())),
            Outcome::Repaint => Ok(Step::Continue),
            Outcome::TakeBack => Ok(Step::TakeBack),
            Outcome::Scroll(..)
            | Outcome::Drag { .. }
            | Outcome::Release
            | Outcome::Copy
            | Outcome::Unpick => {
                self.pointed(&outcome, screen);
                Ok(Step::Continue)
            }
            Outcome::Submit(text) => {
                if let Some(full) = screen.full.as_mut() {
                    full.scroll(crate::full::Move::End);
                }
                let step = self.run_line(text);
                self.answered_here(step, screen, size)
            }
            Outcome::Interrupt => Ok(Step::Interrupt),
            Outcome::Quit => Ok(Step::Quit),
            Outcome::Arm => {
                self.armed = true;
                Ok(Step::Continue)
            }
            Outcome::Resized => {
                if self.login_resized() {
                    screen.sized(size.height);
                    return Ok(Step::Continue);
                }
                self.resized(screen, size.height).map(|()| Step::Continue)
            }
            Outcome::Screen(key) => self.usage_key(key, screen, scene, size),
            Outcome::Page(Page::Open) => {
                self.pager = Some(self.open_pager(scene, size));
                screen.overlay(true).map(|()| Step::Continue)
            }
            Outcome::Page(Page::Close) => {
                self.pager = None;
                self.showing = Showing::Transcript;
                screen.overlay(false).map(|()| Step::Continue)
            }
            Outcome::Pick(key) => self.pick(key, screen, scene),
            Outcome::Click { column, row } => self.click((column, row), screen, scene, size),
            Outcome::Page(key) => {
                self.paged(key, scene, size);
                Ok(Step::Continue)
            }
        }
    }

    fn room(&self, size: Size) -> Room {
        Room {
            width: size.width,
            measure: self.measure,
            draw: self.draw,
        }
    }

    /// Paint if the clock says a frame is due. The bytes written, if any.
    pub fn paint<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
        doing: &str,
    ) -> io::Result<Option<usize>> {
        self.follow_size(screen, size);
        self.hear_record();
        if !self.clock.due(now_ms) {
            return Ok(None);
        }
        self.ask.now = now_ms;
        let own = match self.paint_login(screen, scene, size)? {
            Some(bytes) => Some(bytes),
            None => self.paint_usage(screen, scene, size)?,
        };
        if let Some(bytes) = own {
            self.clock.painted(now_ms);
            return Ok(Some(bytes));
        }
        let room = self.room(size);
        let rows = self.menu_rows(scene, room);
        self.surface.set_menu(rows);
        let roster = Self::roster(scene);
        self.shared.set_rows(!roster.is_empty());
        let was = self.picker.mode;
        if self.picker.settle(&roster) {
            self.shared.close();
            self.surface.take_mail();
            self.crossed(was, screen)?;
        }
        if self.pager.is_some() {
            return self.paint_pager(now_ms, screen, scene, size);
        }
        let focus = self.picker.focus.filter(|_| self.picker.mode == Mode::List);
        let (agents, hits) = agent_rows::agent_rows_with(scene, room, focus);
        self.hits = hits;
        self.mouse(!agents.is_empty(), screen)?;
        // The agent rows stand under the box: it has that much less.
        let over = Size {
            height: size.height.saturating_sub(agents.len()),
            ..size
        };
        let boxed = self.decide(scene, room, over, screen)?;
        let working = self.working(scene, now_ms, room);
        let above = if boxed > 0 {
            // The status box under it is three rows.
            boxed.saturating_add(3)
        } else {
            (PROMPT_ROWS.saturating_add(CHROME_ROWS)).saturating_add(working.len())
        };
        self.surface.set_working(working);
        let chrome = above.saturating_add(agents.len());
        let rows = if screen.full.is_some() {
            FULL_ROWS
        } else {
            LIVE_ROWS.min(size.height.saturating_sub(chrome).max(1))
        };
        let frame = self.composer.compose(scene, room, rows);
        self.ask.top = frame.live.len();
        let bar = self.status(scene, doing, roster.len(), room);
        let to = self.addressee(scene);
        let to = (!self.hits.is_empty()).then_some(to.as_str());
        screen.paint(self.surface.frame(frame, room, bar, agents, to))?;
        self.clock.painted(now_ms);
        self.draw_again();
        Ok(Some(screen.last_bytes))
    }

    /// Who the prompt is addressed to: the root, or the child a line of
    /// mail is for (`tester ✉`).
    fn addressee(&self, scene: &Scene) -> String {
        match (self.picker.mailing)
            .and_then(|agent| scene.agents.iter().find(|row| row.agent == agent))
        {
            Some(row) => format!("{} ✉", row.name),
            None => Self::root(scene),
        }
    }

    /// Whether a screen of its own, the pager or the picker has the keys.
    pub fn paging(&self) -> bool {
        let screens = self.login.is_some() || self.usage.is_some();
        self.pager.is_some() || screens || self.picker.mode != Mode::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load::agents, theme::cells};
    use writfold_harness_view::clock::Cause;

    /// The status line counts every agent, in the inline frame and in an
    /// opened one, whatever the agent rows fold.
    #[test]
    fn the_agent_count_is_the_roster_not_the_rows_shown() -> io::Result<()> {
        let scene = agents();
        let total = Present::roster(&scene).len();
        let size = Size {
            width: 100,
            height: 40,
        };
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        present.clock.mark(Cause::Input);
        present.paint(0, &mut screen, &scene, size, "idle")?;
        let inline = format!("{total} agents");
        let sink = String::from_utf8_lossy(&screen.finish()?).into_owned();
        assert!(sink.contains(&inline), "{sink}");
        let mut screen = Inline::new(Vec::new());
        present.picker.key(
            writfold_harness_view::picker::Key::Down,
            &Present::roster(&scene),
        );
        present.picker.key(
            writfold_harness_view::picker::Key::Enter,
            &Present::roster(&scene),
        );
        present.crossed(Mode::List, &mut screen)?;
        present.clock.mark(Cause::Input);
        present.paint(1000, &mut screen, &scene, size, "idle")?;
        let sink = String::from_utf8_lossy(&screen.finish()?).into_owned();
        assert!(sink.contains(&inline), "{sink}");
        Ok(())
    }

    /// A resize is followed by the size of the frame, not by its event: the
    /// loop may still hold the old size when the event comes.
    #[test]
    fn the_full_screen_follows_the_size_it_is_painted_for() -> io::Result<()> {
        let scene = agents();
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        screen.go_full(30)?;
        let was = Size {
            width: 100,
            height: 30,
        };
        present.clock.mark(Cause::Input);
        present.paint(0, &mut screen, &scene, was, "idle")?;
        present.input(Input::Resize, &mut screen, &scene, was)?;
        let now = Size {
            width: 70,
            height: 20,
        };
        let before = screen.last_bytes;
        assert!(
            present
                .paint(1000, &mut screen, &scene, now, "idle")?
                .is_some()
        );
        assert!(before > 0 && screen.last_bytes > 0);
        crate::terminal::overlay(false);
        let sink = String::from_utf8_lossy(&screen.finish()?).into_owned();
        let last = sink.rsplit("\x1b[?2026h").next().unwrap_or_default();
        assert!(last.contains("\x1b[20;1H"), "the last row is painted");
        assert!(!last.contains("\x1b[21;1H"), "and none under it");
        Ok(())
    }
}
