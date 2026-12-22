//! The mouse: when it is reported, and what a press means.
use super::{Present, Size, Step};
use crate::{
    clipboard,
    full::Unit,
    inline::Inline,
    surface::Outcome,
    terminal::{DRAG_ON, MOUSE_OFF, MOUSE_ON},
};
use std::io::{self, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use writfold_harness_view::{clock::Cause, live::Composer, picker::Key as PickKey, scene::Scene};

/// Two presses this close are a double press.
const AGAIN: Duration = Duration::from_millis(400);
/// How long the word that something was copied stays.
const SAID: Duration = Duration::from_secs(3);

/// What the program or the terminal did with a copy.
type Copied = Result<Option<String>, String>;

/// The mouse button's and the clipboard's side of the presenter.
#[derive(Default)]
pub(super) struct Hand {
    /// The last press: when, where, and how many in a row.
    last: Option<(Instant, (u16, u16), u8)>,
    /// The copy under way, and how many letters it has.
    copying: Option<(Receiver<Copied>, usize)>,
    /// What was said about it, and when.
    said: Option<(Instant, String)>,
}

impl Hand {
    /// How the last copy went, for a while.
    pub fn said(&self) -> Option<&str> {
        self.said.as_ref().map(|(_, text)| text.as_str())
    }

    /// What a press here takes: the second in a row a word, the third a line.
    fn press(&mut self, at: (u16, u16), now: Instant) -> Unit {
        let count = match self.last {
            Some((when, place, count)) if place == at && now.duration_since(when) < AGAIN => {
                count.saturating_add(1)
            }
            _ => 1,
        };
        self.last = Some((now, at, count));
        match count {
            1 => Unit::Cell,
            2 => Unit::Word,
            _ => Unit::Line,
        }
    }
}

impl Present {
    /// A press on a row of the screen: an agent row focuses, opens or
    /// returns. Only where a screen row names a row of the region: always
    /// on an opened agent's screen, whose chrome is fixed at the bottom,
    /// and inline once what was written fills the screen.
    pub(super) fn click<W: Write>(
        &mut self,
        (column, row): (u16, u16),
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if self.pager.is_none()
            && let Some(full) = screen.full.as_mut()
        {
            let unit = self.hand.press((column, row), Instant::now());
            if full.text.press((row.into(), column.into()), unit) {
                return Ok(Step::Continue);
            }
        }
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

    /// The window, the selection and the clipboard (#873).
    pub(super) fn pointed<W: Write>(&mut self, what: &Outcome, screen: &mut Inline<W>) {
        let Some(full) = screen.full.as_mut().filter(|_| self.pager.is_none()) else {
            return;
        };
        match what {
            Outcome::Scroll(by) => full.scroll(*by),
            Outcome::Drag { column, row } => {
                full.text.drag(((*row).into(), (*column).into()));
            }
            Outcome::Release | Outcome::Copy => {
                if let Some(text) = full.picked() {
                    self.copy(text);
                }
                // Copied by hand: the next Ctrl+C is the prompt's again.
                if *what == Outcome::Copy {
                    full.text.unpick();
                }
            }
            _ => {}
        }
        self.shared.set_picked(full.picked().is_some());
    }

    /// Copy on a thread of its own: the program may take a while.
    fn copy(&mut self, text: String) {
        let (to, from) = channel();
        let count = text.chars().count();
        std::thread::spawn(move || {
            let ways = clipboard::ways(
                |name| std::env::var_os(name).is_some_and(|value| !value.is_empty()),
                cfg!(target_os = "macos"),
            );
            // The loop may have ended: then no one waits for the word.
            to.send(clipboard::copy(&ways, &text)).ok();
        });
        self.hand.copying = Some((from, count));
    }

    /// Say how a copy went, for a while.
    pub fn copied<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        if (self.hand.said.as_ref()).is_some_and(|(when, _)| when.elapsed() >= SAID) {
            self.hand.said = None;
            self.clock.mark(Cause::Input);
        }
        let Some((from, count)) = &self.hand.copying else {
            return Ok(());
        };
        let Ok(done) = from.try_recv() else {
            return Ok(());
        };
        let text = match &done {
            Ok(_) if *count == 1 => "copied 1 character".to_owned(),
            Ok(_) => format!("copied {count} characters"),
            Err(why) => format!("not copied: {why}"),
        };
        self.hand.copying = None;
        // In the status line: a row more would move the text under the
        // pointer.
        self.hand.said = Some((Instant::now(), text));
        self.clock.mark(Cause::Input);
        match done {
            Ok(Some(bytes)) => screen.raw(&bytes),
            _ => Ok(()),
        }
    }

    /// Follow the terminal's size, as each frame is given it: the word that
    /// it changed can come before the new size or after it. At another width
    /// every row is laid out again: the full screen keeps them, where the
    /// shell's scrollback had them for good.
    pub(super) fn follow_size<W: Write>(&mut self, screen: &mut Inline<W>, size: Size) {
        let now = (size.width, size.height);
        let Some(full) = screen.full.as_mut().filter(|_| self.laid != now) else {
            return;
        };
        let was = std::mem::replace(&mut self.laid, now);
        full.sized(size.height);
        if was.0 != size.width {
            full.forget();
            self.composer = Composer::default();
        }
        self.clock.mark(Cause::Input);
    }

    /// Mouse reporting follows the agent rows inline: on while they show. On
    /// the full screen it is always on, unless the operator turned it off.
    pub(super) fn mouse<W: Write>(&mut self, want: bool, screen: &mut Inline<W>) -> io::Result<()> {
        let full = screen.full.is_some();
        let want = self.how.mouse && (want || full);
        if want == self.mouse {
            return Ok(());
        }
        self.mouse = want;
        screen.raw(match (want, full) {
            (true, true) => DRAG_ON,
            (true, false) => MOUSE_ON,
            (false, _) => MOUSE_OFF,
        })
    }
}
