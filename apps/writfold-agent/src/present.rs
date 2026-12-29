//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{
    self, Input, Page,
    look::{RawEvent, ReaderWake},
    owner::ScreenOwner,
    pick::Local,
};
use crate::inline::Inline;
use crate::surface::{CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use crate::{look::Sheet, pager::Pager};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::Arc;
use writfold_harness::event::ModelChoice;
#[cfg(test)]
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::{Draw, Measure, Room};
use writfold_harness_view::picker::{Item, Mode, Picker};
use writfold_harness_view::slash;
use writfold_harness_view::{
    clock::{Cause, FrameClock},
    declared::Declared,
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
mod due;
mod effort;
mod files;
pub(crate) mod goal;
#[cfg(test)]
mod inert_tests;
mod input;
mod menu;
mod modes;
mod offer;
mod open;
mod paint;
#[cfg(test)]
mod paste_tests;
mod plan;
mod pointer;
mod presence;
mod refused;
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

pub use due::after;
pub use files::Bringing;
pub use step::Step;

/// How many transcript rows the live region may take above the prompt.
pub const LIVE_ROWS: usize = 12;

/// The terminal's size as the loop last saw it.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub width: usize,
    pub height: usize,
}

impl Size {
    /// Of the terminal's columns and rows.
    pub fn of((width, height): (usize, usize)) -> Self {
        Size { width, height }
    }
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
    /// A change the pager did not paint, being too soon after its last.
    stale: bool,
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
    /// Which agent or task each row of the last frame is, from the first.
    hits: Vec<Option<Item>>,
    /// Rows the chrome takes below an opened agent's transcript.
    open_chrome: usize,
    /// Whether mouse reporting is on: only while agent rows show.
    mouse: bool,
    /// Owner-thread input decoder, prompt editor, and recall (#1796).
    pub(crate) reader: edge::Reader,
    /// Single-threaded UI flags on the owner thread (zero atomics/locks, #1796).
    pub(crate) local: Local,
    /// Lean-proved screen owner driving `owner::{step, due}` (#1795, #1796).
    pub(crate) owner: ScreenOwner,
    /// Wake/park handle shared with the reader thread (~55 lines, #1796).
    pub reader_wake: Arc<ReaderWake>,
    /// Raw terminal events held in arrival order while an `@` file pick waits
    /// up to 200 ms for rows from the names thread (#1796).
    kept_raw: VecDeque<RawEvent>,
    /// Deadline (ms) for the active `@` pick wait, if any.
    pick_wait_until: Option<u64>,
    /// The decision box of the request in front (#551).
    ask: boxed::Asking,
    /// The command menu (`/`) and the note a refused command leaves.
    menu: slash::Menu,
    /// The list of models was last drawn too short to choose on: Enter and
    /// the arrows change nothing (#1375).
    short: std::cell::Cell<bool>,
    /// What the operator's files say of efforts (#1382), and whether this
    /// session has chosen one.
    pub kept: crate::efforts::Kept,
    set_here: bool,
    /// What the provider said of the models' own efforts (#1573).
    pub reported: crate::providers::reported::Reported,
    /// What the row of the last choice ends with: what was remembered.
    pub row_end: Option<String>,
    /// The choices of model and effort that were sent and not yet said to be
    /// in use, in their order: the next one is compared with the last.
    chosen: Vec<ModelChoice>,
    /// The rewind list is open, on this prompt (#454).
    rewind: Option<List>,
    login: Option<sign_in::Open>,
    note: Option<String>,
    /// Why the last paste did not go in; it stays until a key.
    refused: Option<String>,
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
    /// The box of the first start (#1062).
    offer: Option<writfold_harness_view::offer_box::Offer>,
    /// What the title says and when the bell rang (#1589, #950).
    presence: writfold_harness_view::presence::Presence,
    /// Last typing-grace state sent to the engine (`TaskEvent::Typing`, #950).
    typing_sent: bool,
    /// Shared task manager for viewing opened task output in the pager (#950).
    pub tasks: crate::tools::tasks::TaskManager,
    open_box: Option<writfold_harness_view::open_box::OpenBox>,
    goal_box: Option<writfold_harness_view::goal::GoalBox>,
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
    /// The `@` list (#1043).
    pub files: files::Listed,
    /// The presses, the copy under way and what it said.
    hand: pointer::Hand,
    /// The size the full screen was last painted for.
    laid: (usize, usize),
    /// How the terminal is used.
    pub how: crate::roots::Screen,
    /// What the threads it starts wake the loop with (#1793).
    pub wake: crate::wake::Bell,
    /// Changes that waited for the loop's longest sleep to end: a source or
    /// a deadline that was forgotten.
    pub forgotten: u64,
    /// The longest sleep has just ended, and nothing had come.
    pub slow: bool,
    /// The `/usage` screen, while it is open (#961).
    usage: Option<usage::Open>,
    /// The `/show-plan` screen, while it is open (#1654), and the plan it
    /// and the row over the status line draw.
    plan: Option<plan::Open>,
    watch: Option<plan::Watch>,
    /// The `/mode` screen, from the command until it is left (#1435).
    modes: Option<modes::Open>,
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
            clock: FrameClock::default(),
            pager: None,
            paged_at: None,
            page_key: false,
            stale: false,
            measure,
            now: crate::auth::now,
            draw: Draw::Full,
            picker: Picker::default(),
            armed: false,
            hits: Vec::new(),
            open_chrome: 0,
            mouse: false,
            reader: edge::Reader::default(),
            local: Local::default(),
            owner: ScreenOwner::default(),
            reader_wake: Arc::new(ReaderWake::new()),
            kept_raw: VecDeque::new(),
            pick_wait_until: None,
            ask: boxed::Asking::default(),
            menu: slash::Menu::default(),
            rewind: None,
            login: None,
            note: None,
            refused: None,
            asking: None,
            short: Default::default(),
            chosen: Vec::new(),
            kept: crate::efforts::Kept::default(),
            reported: Default::default(),
            set_here: false,
            row_end: None,
            listed_children: false,
            cut_at: 0,
            models: Models::default(),
            sessions: Sessions::default(),
            drafts: Default::default(),
            review: None,
            offer: None,
            presence: writfold_harness_view::presence::Presence::default(),
            typing_sent: false,
            tasks: crate::tools::tasks::TaskManager::default(),
            open_box: None,
            goal_box: None,
            declared: Declared::default(),
            filled: None,
            showing: Showing::Transcript,
            reading: None,
            turn: None,
            sent: sent::Sent::default(),
            files: files::Listed::default(),
            turns: 0,
            hand: pointer::Hand::default(),
            laid: (0, 0),
            how: crate::roots::Screen::default(),
            wake: Default::default(),
            forgotten: 0,
            slow: false,
            usage: None,
            plan: None,
            watch: None,
            modes: None,
            keyed: false,
            record: Default::default(),
            codex: Default::default(),
            own: None,
            heard_left: 0,
        }
    }

    /// The presenter of the session that follows this one in the same
    /// terminal: keeps the reader wake, recall history, and screen settings.
    pub fn next<W: Write>(&mut self, fields: Fields, screen: &mut Inline<W>) -> io::Result<Self> {
        self.mouse(false, screen)?;
        if let Some(full) = screen.full.as_mut() {
            full.forget();
        }
        let (recall, pending) = self.reader.take_recall();
        let reader_wake = self.reader_wake.clone();
        reader_wake.sync_box(false, None);
        reader_wake.set_editable(false);
        let mut next = Present {
            reader_wake,
            how: self.how,
            wake: self.wake.clone(),
            forgotten: self.forgotten,
            slow: false,
            draw: self.draw,
            kept: self.kept.clone(),
            reported: self.reported.clone(),
            ..Present::new(fields, self.measure)
        };
        next.reader.restore_recall(recall, pending);
        next.local.full = self.local.full;
        Ok(next)
    }

    /// Take one input; edits and the pager are handled here.
    pub(super) fn taken<W: Write>(
        &mut self,
        input: Input,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        self.clock.mark(Cause::Input);
        self.surface.set_fill(screen.theme().filled());
        let Some(input) = self.files_input(input) else {
            return Ok(Step::Continue);
        };
        self.noted(&input);
        if let Some(text) = self.filled.take()
            && matches!(&input, Input::Draft { text, .. } if text.is_empty())
        {
            self.surface.load(&text);
            return Ok(Step::Continue);
        }
        match &input {
            Input::Draft { text, .. } => self.drafted(text),
            Input::Submit(text) | Input::Prompt(text) => self.brings(text),
            Input::Keyboard if self.owner.given() => self.close_lists_for_box(screen)?,
            _ => {}
        }
        let outcome = self.surface.take(input);
        self.typed(&outcome, screen);
        match outcome.clone() {
            Outcome::Box(front, key) => Ok(self.box_key((front, key), scene)),
            Outcome::Menu(key) => self.menu_answered(key, screen, scene, size),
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
            Outcome::Submit(_) | Outcome::Prompt(_) => {
                if let Some(full) = screen.full.as_mut() {
                    full.scroll(crate::full::Move::End);
                }
                let step = match outcome {
                    Outcome::Prompt(text) => Step::Submit(text),
                    Outcome::Submit(line) => self.run_line(line, scene),
                    _ => Step::Continue,
                };
                self.answered_here(step, screen, size)
            }
            Outcome::Interrupt => Ok(Step::Interrupt),
            Outcome::Quit => Ok(Step::Quit),
            Outcome::Arm => {
                self.armed = true;
                Ok(Step::Continue)
            }
            Outcome::Resized => self.relaid(screen, size.height).map(|()| Step::Continue),
            Outcome::Screen(key) if self.usage.is_some() => {
                self.usage_key(key, screen, scene, size)
            }
            Outcome::Screen(key) if self.plan.is_some() => self.plan_key(key, screen, scene, size),
            Outcome::Screen(key) => self.modes_key(key, screen, scene),
            Outcome::Page(Page::Open) => {
                self.pager = Some(self.open_pager(scene, size));
                screen.overlay(true).map(|()| Step::Continue)
            }
            Outcome::Page(Page::Close) => {
                self.pager = None;
                self.showing = Showing::Transcript;
                self.page_closed(screen).map(|()| Step::Continue)
            }
            Outcome::Pick(key) => self.pick(key, screen, scene),
            Outcome::Click(place, times) => self.click((place, times), screen, scene, size),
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

    /// Whether a screen of its own, the pager or the picker has the keys.
    pub fn paging(&self) -> bool {
        let screens = self.login.is_some() || self.usage.is_some() || self.modes.is_some();
        let screens = screens || self.plan.is_some();
        self.pager.is_some() || screens || self.picker.mode != Mode::Off
    }
}

/// A prompt on one row of a list, with what a terminal would act on named.
fn flat(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    writfold_harness_view::inert::shown(&words, " ", &[]).text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load::agents, theme::cells};
    use writfold_harness_view::clock::Cause;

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
        present.paint(0, &mut screen, &scene, was)?;
        present.input(Input::Resize, &mut screen, &scene, was)?;
        let now = Size {
            width: 70,
            height: 20,
        };
        let before = screen.last_bytes;
        assert!(present.paint(1000, &mut screen, &scene, now)?.is_some());
        assert!(before > 0 && screen.last_bytes > 0);
        crate::terminal::overlay(false);
        let sink = String::from_utf8_lossy(&screen.finish()?).into_owned();
        let last = sink.rsplit("\x1b[?2026h").next().unwrap_or_default();
        assert!(last.contains("\x1b[20;1H"), "the last row is painted");
        assert!(!last.contains("\x1b[21;1H"), "and none under it");
        Ok(())
    }
}
#[cfg(test)]
mod counts_tests;
#[cfg(test)]
mod facts_tests;
#[cfg(test)]
mod load_tests;
