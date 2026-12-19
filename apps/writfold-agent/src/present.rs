//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{Input, Page, pick::Shared};
use crate::inline::Inline;
use crate::pager::Pager;
use crate::surface::{CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use crate::terminal::{MOUSE_OFF, MOUSE_ON};
use std::io::{self, Write};
use std::sync::Arc;
use writfold_harness::id::AgentId;
use writfold_harness_view::decide::Reply;
use writfold_harness_view::openview;
use writfold_harness_view::picker::{self, Action, Key as PickKey, Mode, Picker};
use writfold_harness_view::slash;
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    layout::{Measure, Room},
    line::Line,
    live::{self, Composer},
    scene::Scene,
    status::{self, Fields, Held},
};

mod boxed;
mod menu;
mod request;
mod screens;

/// How many transcript rows the live region may take above the prompt.
pub const LIVE_ROWS: usize = 12;

/// What the loop must do after an input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Step {
    Continue,
    Submit(String),
    Interrupt,
    Quit,
    /// The operator stopped this agent from the picker.
    Stop(AgentId),
    /// The operator wrote this line of mail to a child.
    Mail(AgentId, String),
    /// The operator answered the request in the box.
    Answer(Reply),
    /// The operator switched the mode (#550).
    Mode(writfold_harness::event::Mode),
    /// The operator ran a command of the composer (`/`).
    Slash(slash::Command),
}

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
    note: Option<String>,
    /// The pager shows the request in front, not the transcript.
    requesting: bool,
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
            note: None,
            requesting: false,
        }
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
        match self.surface.take(input) {
            Outcome::Box(key) => Ok(self.decide_key(key, scene)),
            Outcome::Menu(key) => Ok(self.menu_key(key, scene)),
            Outcome::Mode => Ok(Step::Mode(if scene.confirm {
                writfold_harness::event::Mode::Auto
            } else {
                writfold_harness::event::Mode::Confirm
            })),
            Outcome::Repaint => Ok(Step::Continue),
            Outcome::Submit(text) => Ok(self.run_line(text)),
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
                self.requesting = false;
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

    /// Who has the keys, for the status box's hints.
    fn held(&self, scene: &Scene, rows: bool) -> Held {
        match self.picker.mode {
            _ if self.shared.boxed() => Held::Decide,
            _ if self.picker.confirm.is_some() => Held::Confirm,
            _ if self.picker.mailing.is_some() => Held::Mail,
            Mode::List => Held::List,
            Mode::Open => Held::Open,
            Mode::Off => Held::Prompt {
                working: scene.working(AgentId::MAIN),
                rows: rows && self.surface.draft_empty(),
            },
        }
    }

    /// The status box: its fields as the scene says, then what the
    /// session is doing and the keys that act now.
    fn status(&self, scene: &Scene, doing: &str, rows: usize, room: Room) -> [Line; 2] {
        let asked = (self.picker.confirm).and_then(|agent| openview::asked(scene, agent));
        let mailing = (self.picker.mailing)
            .and_then(|agent| scene.agents.iter().find(|row| row.agent == agent))
            .map(|row| format!("mail to {}", row.name));
        let doing = asked
            .as_deref()
            .or(mailing.as_deref())
            .or(self.armed.then_some("ctrl+c again to exit"))
            .unwrap_or(doing);
        let owes = scene.owes(AgentId::MAIN);
        let fields = Fields {
            agents: (rows > 0).then_some(rows),
            confirm: scene.confirm,
            owes: owes.map(str::to_owned),
            uncertain: scene.uncertain(),
            ..self.fields.clone()
        };
        let hints = status::hints(self.held(scene, rows > 0));
        [
            status::first(&fields, room),
            status::second(doing, owes.is_some(), &hints, room),
        ]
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
                None => pager.screen(&rows, size.height, screen.theme()),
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
        let above = if boxed > 0 {
            boxed.saturating_add(2)
        } else {
            PROMPT_ROWS.saturating_add(CHROME_ROWS)
        };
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

    /// The name of the agent a submit goes to.
    fn root(scene: &Scene) -> String {
        (scene.agents.iter())
            .find(|row| row.parent.is_none())
            .map_or_else(|| "main".to_owned(), |row| row.name.clone())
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
