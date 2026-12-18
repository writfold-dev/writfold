//! What the operator sees and does, between the engine and the terminal:
//! the transcript's live rows, the prompt and footer, the Ctrl+O pager and
//! when to paint. The demo and the live load test share it, so the load
//! test measures the same surface the demo shows.
use crate::edge::{Input, Page};
use crate::inline::Inline;
use crate::pager::{self, Pager};
use crate::surface::{self, CHROME_ROWS, Outcome, PROMPT_ROWS, Surface};
use std::io::{self, Write};
use writfold_harness_view::{
    clock::{Cause, FRAME_INTERVAL_MS, FrameClock},
    layout::{Measure, Room},
    live::{self, Composer},
    scene::Scene,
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
}

/// The least time between two pager frames caused by streams.
const PAGER_MS: u64 = 250;

impl Present {
    pub fn new(place: &str, measure: Measure) -> Self {
        Present {
            surface: Surface::new(place),
            composer: Composer::default(),
            clock: FrameClock::new(FRAME_INTERVAL_MS),
            pager: None,
            paged_at: None,
            page_key: false,
            measure,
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
            Outcome::Page(key) => {
                let room = self.room(size);
                if let Some(pager) = self.pager.as_mut() {
                    let total = pager::transcript(scene, room).len();
                    pager.moved(key, total, size.height.saturating_sub(1));
                }
                Ok(Step::Continue)
            }
        }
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
        if let Some(pager) = &self.pager {
            let recent = (self.paged_at).is_some_and(|at| now_ms.saturating_sub(at) < PAGER_MS);
            if recent && !self.page_key {
                // Settle the clock so the loop sleeps until the next frame.
                self.clock.painted(now_ms);
                return Ok(None);
            }
            let shown = pager.screen(&pager::transcript(scene, room), size.height, screen.theme());
            screen.raw(&shown)?;
            self.clock.painted(now_ms);
            (self.paged_at, self.page_key) = (Some(now_ms), false);
            return Ok(Some(shown.len()));
        }
        let agents = live::agent_rows(scene, room);
        let chrome = (PROMPT_ROWS.saturating_add(CHROME_ROWS)).saturating_add(agents.len());
        let rows = LIVE_ROWS.min(size.height.saturating_sub(chrome).max(1));
        let frame = self.composer.compose(scene, room, rows);
        let activity = surface::activity(doing);
        screen.paint(self.surface.frame(frame, room, &activity, agents))?;
        self.clock.painted(now_ms);
        Ok(Some(screen.last_bytes))
    }

    /// Whether the pager has the screen.
    pub fn paging(&self) -> bool {
        self.pager.is_some()
    }
}
