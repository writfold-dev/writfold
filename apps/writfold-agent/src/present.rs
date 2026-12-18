//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{Input, Page, pick::Shared};
use crate::inline::Inline;
use crate::pager::Pager;
use crate::surface::{CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use std::io::{self, Write};
use std::sync::Arc;
use writfold_harness::id::AgentId;
use writfold_harness_view::picker::{self, Action, Key as PickKey, Mode, Picker};
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    layout::{Measure, Room},
    line::Line,
    live::{self, Composer},
    scene::Scene,
    status::{self, Fields, Held},
};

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
    /// What the input thread is told about the picker.
    pub shared: Arc<Shared>,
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
            shared: Arc::default(),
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
        match self.surface.take(input) {
            Outcome::Repaint => Ok(Step::Continue),
            Outcome::Submit(text) => Ok(Step::Submit(text)),
            Outcome::Interrupt => Ok(Step::Interrupt),
            Outcome::Quit => Ok(Step::Quit),
            Outcome::Resized => screen.resized().map(|()| Step::Continue),
            Outcome::Page(Page::Open) => {
                let (pager, enter) = Pager::open();
                self.pager = Some(pager);
                screen.raw(enter).map(|()| Step::Continue)
            }
            Outcome::Page(Page::Close) => {
                self.pager = None;
                screen.raw(Pager::close())?;
                screen.resized().map(|()| Step::Continue)
            }
            Outcome::Pick(key) => self.pick(key, screen, scene),
            Outcome::Page(key) => {
                let room = self.room(size);
                let only = self.opened();
                if let Some(pager) = self.pager.as_mut() {
                    let total =
                        writfold_harness_view::transcript::transcript(scene, room, only).len();
                    pager.moved(key, total, size.height.saturating_sub(1));
                }
                Ok(Step::Continue)
            }
        }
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
        Ok(match action {
            Some(Action::Stop(agent)) => Step::Stop(agent),
            None => Step::Continue,
        })
    }

    /// Who has the keys, for the status box's hints.
    fn held(&self, scene: &Scene, rows: bool) -> Held {
        match self.picker.mode {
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
        let owes = scene.owes(AgentId::MAIN);
        let fields = Fields {
            agents: (rows > 0).then_some(rows),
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
        let room = self.room(size);
        let roster = Self::roster(scene);
        self.shared.set_rows(!roster.is_empty());
        let was = self.picker.mode;
        if self.picker.settle(&roster) {
            self.shared.close();
            self.crossed(was, screen)?;
        }
        let only = self.opened();
        if let Some(pager) = self.pager.as_mut() {
            pager.title = only
                .and_then(|agent| scene.agents.iter().find(|row| row.agent == agent))
                .map(|row| {
                    let keys: Vec<&str> = (status::hints(Held::Open).iter())
                        .map(|hint| hint.text)
                        .collect();
                    format!("{} · {} · {}", row.name, row.status, keys.join(" · "))
                });
        }
        if let Some(pager) = &self.pager {
            let recent = (self.paged_at).is_some_and(|at| now_ms.saturating_sub(at) < PAGER_MS);
            if recent && !self.page_key {
                // Settle the clock so the loop sleeps until the next frame.
                self.clock.painted(now_ms);
                return Ok(None);
            }
            let shown = pager.screen(
                &writfold_harness_view::transcript::transcript(scene, room, only),
                size.height,
                screen.theme(),
            );
            screen.raw(&shown)?;
            self.clock.painted(now_ms);
            (self.paged_at, self.page_key) = (Some(now_ms), false);
            return Ok(Some(shown.len()));
        }
        let focus = self.picker.focus.filter(|_| self.picker.mode == Mode::List);
        let agents = live::agent_rows(scene, room, focus);
        let chrome = (PROMPT_ROWS.saturating_add(CHROME_ROWS)).saturating_add(agents.len());
        let rows = LIVE_ROWS.min(size.height.saturating_sub(chrome).max(1));
        let frame = self.composer.compose(scene, room, rows);
        let bar = self.status(scene, doing, roster.len(), room);
        screen.paint(self.surface.frame(frame, room, bar, agents))?;
        self.clock.painted(now_ms);
        Ok(Some(screen.last_bytes))
    }

    /// Whether the pager or the picker has the keys.
    pub fn paging(&self) -> bool {
        self.pager.is_some() || self.picker.mode != Mode::Off
    }
}
