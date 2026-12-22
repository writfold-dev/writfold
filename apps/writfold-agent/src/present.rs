//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{Input, Page, pick::Shared};
use crate::inline::Inline;
use crate::surface::{CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use crate::terminal::{MOUSE_OFF, MOUSE_ON};
use crate::{look::Sheet, pager::Pager};
use std::io::{self, Write};
use std::sync::Arc;
use writfold_harness::id::AgentId;
use writfold_harness_view::picker::{self, Action, Key as PickKey, Mode, Picker};
use writfold_harness_view::slash;
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    declared::Declared,
    layout::{Measure, Room},
    list::List,
    live::{self, Composer},
    models::Models,
    scene::Scene,
    sessions::Sessions,
    status::Fields,
    working::Turn,
};

mod boxed;
mod menu;
mod request;
mod rewind;
mod screens;
mod sign_in;
mod status_box;
mod step;
mod turn;

pub use step::Step;

/// How many transcript rows the live region may take above the prompt.
pub const LIVE_ROWS: usize = 12;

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
    login: Option<crate::login::Dialog>,
    note: Option<String>,
    /// The context size at which a cut is asked for; zero for never (#560).
    pub cut_at: u64,
    /// The models `/model` lists, and the one a new session uses (#848).
    pub models: Models,
    /// The earlier sessions `/resume` lists (#849).
    pub sessions: Sessions,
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
    /// How the terminal is used.
    pub how: crate::roots::Screen,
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
            cut_at: 0,
            models: Models::default(),
            sessions: Sessions::default(),
            declared: Declared::default(),
            filled: None,
            showing: Showing::Transcript,
            reading: None,
            turn: None,
            turns: 0,
            how: crate::roots::Screen::default(),
        }
    }

    /// The presenter of the session that follows this one in the same
    /// terminal: nothing is kept but what the input thread shares.
    pub fn next<W: Write>(&mut self, fields: Fields, screen: &mut Inline<W>) -> io::Result<Self> {
        self.mouse(false, screen)?;
        let shared = self.shared.clone();
        Ok(Present {
            shared,
            how: self.how,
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
        if let Input::Draft { text, .. } = &input {
            self.menu.typed();
            // The empty draft after Enter must not wipe what Enter said.
            if !text.is_empty() {
                self.note = None;
            }
        }
        if let Some(text) = self.filled.take()
            && matches!(&input, Input::Draft { text, .. } if text.is_empty())
        {
            self.surface.load(&text);
            return Ok(Step::Continue);
        }
        let outcome = self.surface.take(input);
        match outcome.clone() {
            Outcome::Box(key) => Ok(self.decide_key(key, scene)),
            Outcome::Menu(key) => {
                let step = self.menu_key(key, scene);
                self.helped(step, screen, size)
            }
            Outcome::Rewind(key) => Ok(self.rewind_key(key, scene)),
            Outcome::Login(..) | Outcome::Masked(..) | Outcome::Entered(..) => {
                Ok(self.login_input(&outcome))
            }
            Outcome::Mode => Ok(Step::Mode(scene.mode_to_switch_to())),
            Outcome::Repaint => Ok(Step::Continue),
            Outcome::Submit(text) => {
                let step = self.run_line(text);
                self.helped(step, screen, size)
            }
            Outcome::Interrupt => Ok(Step::Interrupt),
            Outcome::Quit => Ok(Step::Quit),
            Outcome::Arm => {
                self.armed = true;
                Ok(Step::Continue)
            }
            Outcome::Resized => {
                screen.sized(size.height);
                screen.resized().map(|()| Step::Continue)
            }
            Outcome::Page(Page::Open) => {
                let (pager, enter) = self.open_pager(scene, size);
                self.pager = Some(pager);
                screen.raw(enter).map(|()| Step::Continue)
            }
            Outcome::Page(Page::Close) => {
                self.pager = None;
                self.showing = Showing::Transcript;
                screen.raw(Pager::close())?;
                screen.resized().map(|()| Step::Continue)
            }
            Outcome::Pick(key) => self.pick(key, screen, scene),
            Outcome::Click { row, .. } => self.click(row, screen, scene, size),
            Outcome::Page(key) => {
                let room = self.room(size);
                let only = self.opened();
                let total = self.pager_rows(scene, room, only).len();
                if let Some(pager) = self.pager.as_mut() {
                    // An opened agent has a breadcrumb above and the chrome
                    // below; the output pager has one status row.
                    let used = if only.is_some() {
                        self.open_chrome.saturating_add(1)
                    } else {
                        1
                    };
                    pager.moved(key, total, size.height.saturating_sub(used).max(1));
                }
                Ok(Step::Continue)
            }
        }
    }

    /// A press on a row of the screen: an agent row focuses, opens or
    /// returns. Only where a screen row names a row of the region: always
    /// on an opened agent's screen, whose chrome is fixed at the bottom,
    /// and inline once what was written fills the screen.
    fn click<W: Write>(
        &mut self,
        row: u16,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if let Some(step) = self.click_choice(row, screen, scene) {
            return Ok(step);
        }
        let hit = if self.pager.is_some() {
            // The chrome is fixed at the bottom of the alternate screen.
            usize::from(row)
                .checked_sub(size.height.saturating_sub(self.hits.len()))
                .and_then(|at| self.hits.get(at).copied().flatten())
        } else {
            // Inline: the agent rows are the region's last rows.
            let first = screen.region_len().saturating_sub(self.hits.len());
            screen
                .region_row(usize::from(row))
                .and_then(|at| at.checked_sub(first))
                .and_then(|at| self.hits.get(at).copied().flatten())
        };
        let Some(agent) = hit else {
            return Ok(Step::Continue);
        };
        let was = self.picker.mode;
        self.picker.key(PickKey::Click(agent), &Self::roster(scene));
        self.crossed(was, screen)?;
        self.shared.moved(self.picker.mode);
        Ok(Step::Continue)
    }

    /// The agent whose transcript the picker has open.
    fn opened(&self) -> Option<AgentId> {
        self.picker.focus.filter(|_| self.picker.mode == Mode::Open)
    }

    fn roster(scene: &Scene) -> Vec<AgentId> {
        picker::roster(scene)
            .into_iter()
            .map(|(agent, _)| agent)
            .collect()
    }

    /// Open or close the agent view when the picker's mode crosses it.
    fn crossed<W: Write>(&mut self, was: Mode, screen: &mut Inline<W>) -> io::Result<()> {
        let now = self.picker.mode;
        if was != Mode::Open && now == Mode::Open {
            let (pager, enter) = Pager::open();
            self.pager = Some(pager);
            return screen.raw(enter);
        }
        if was == Mode::Open && now != Mode::Open {
            self.pager = None;
            screen.raw(Pager::close())?;
            return screen.resized();
        }
        Ok(())
    }

    fn pick<W: Write>(
        &mut self,
        key: PickKey,
        screen: &mut Inline<W>,
        scene: &Scene,
    ) -> io::Result<Step> {
        let was = self.picker.mode;
        let action = self.picker.key(key, &Self::roster(scene));
        self.crossed(was, screen)?;
        if key == PickKey::Mail && self.picker.mailing.is_none() {
            // Refused (the root, or no one): the line the edge began goes.
            self.shared.refuse_mail();
        }
        let line = if matches!(key, PickKey::Send | PickKey::Cancel)
            || (key == PickKey::Mail && self.picker.mailing.is_none())
        {
            self.surface.take_mail()
        } else {
            None
        };
        Ok(match (action, line) {
            (Some(Action::Stop(agent)), _) => Step::Stop(agent),
            (Some(Action::Mail(agent)), Some(text)) => Step::Mail(agent, text.trim().to_owned()),
            (Some(Action::Mail(_)) | None, _) => Step::Continue,
        })
    }

    fn room(&self, size: Size) -> Room {
        Room {
            width: size.width,
            measure: self.measure,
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
        if !self.clock.due(now_ms) {
            return Ok(None);
        }
        self.ask.now = now_ms;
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
        let only = self.opened();
        if let Some(pager) = self.pager.take() {
            // The pager hides the box: no key may answer what is not seen.
            self.shared.set_box(false, false);
            self.surface.set_box(None);
            self.ask.choices = None;
            let recent = (self.paged_at).is_some_and(|at| now_ms.saturating_sub(at) < PAGER_MS);
            if recent && !self.page_key {
                // Settle the clock so the loop sleeps until the next frame.
                self.clock.painted(now_ms);
                self.pager = Some(pager);
                return Ok(None);
            }
            let rows = self.pager_rows(scene, room, only);
            let shown = match only {
                Some(agent) => self.open_screen(&pager, scene, agent, &rows, (size, doing), screen),
                None => pager.screen((self.shows(), &rows), (room, size.height), screen.theme()),
            };
            self.pager = Some(pager);
            screen.raw(&shown)?;
            self.clock.painted(now_ms);
            (self.paged_at, self.page_key) = (Some(now_ms), false);
            return Ok(Some(shown.len()));
        }
        let focus = self.picker.focus.filter(|_| self.picker.mode == Mode::List);
        let (agents, hits) = live::agent_rows_with(scene, room, focus);
        self.hits = hits;
        self.mouse(!agents.is_empty(), screen)?;
        let boxed = self.decide(scene, room, screen)?;
        let working = self.working(scene, now_ms, room);
        let above = if boxed > 0 {
            boxed.saturating_add(2)
        } else {
            (PROMPT_ROWS.saturating_add(CHROME_ROWS)).saturating_add(working.len())
        };
        self.surface.set_working(working);
        let chrome = above.saturating_add(agents.len());
        let rows = LIVE_ROWS.min(size.height.saturating_sub(chrome).max(1));
        let frame = self.composer.compose(scene, room, rows);
        self.ask.top = frame.live.len();
        let bar = self.status(scene, doing, roster.len(), room);
        let to = self.addressee(scene);
        let to = (!self.hits.is_empty()).then_some(to.as_str());
        screen.paint(self.surface.frame(frame, room, bar, agents, to))?;
        self.clock.painted(now_ms);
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

    /// Mouse reporting follows the agent rows: on while they show.
    fn mouse<W: Write>(&mut self, want: bool, screen: &mut Inline<W>) -> io::Result<()> {
        if want == self.mouse {
            return Ok(());
        }
        self.mouse = want;
        screen.raw(if want { MOUSE_ON } else { MOUSE_OFF })
    }

    /// Whether the pager or the picker has the keys.
    pub fn paging(&self) -> bool {
        self.pager.is_some() || self.picker.mode != Mode::Off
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
}
