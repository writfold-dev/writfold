//! The report draft's box on the loop's side (#890): it takes the prompt's
//! place while no request waits, and its keys are the box's.
use super::{Present, Size, Step};
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    inline::Inline,
    look::Sheet,
    terminal::{ENTER_OVERLAY, LEAVE_OVERLAY, MOUSE_OFF, PASTE_OFF, PASTE_ON},
};
use std::io::{self, Write};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{clock::Cause, decide::Key, review_box::Review, scene::Scene};

impl Present {
    pub fn show_review(&mut self, review: Review) {
        self.review = Some(review);
        self.typed_before();
    }

    /// The box, taken away: it was answered.
    pub fn close_review(&mut self) -> Option<Review> {
        self.surface.set_box(None);
        self.shared.set_box(false, false);
        self.shared.set_editable(false);
        self.review.take()
    }

    /// The draft in the box, by its ID.
    pub fn reviewed(&self) -> Option<&str> {
        self.review.as_ref().map(|review| review.id.as_str())
    }

    /// Lend the terminal to `work`, with the input thread parked, and paint
    /// everything again after.
    pub fn lend<W: Write, T>(
        &mut self,
        screen: &mut Inline<W>,
        work: impl FnOnce() -> T,
    ) -> io::Result<T> {
        if !self.shared.take_terminal() {
            return Err(io::Error::other("the terminal's input did not stop"));
        }
        let full = screen.full.is_some();
        // The next frame turns the mouse on again.
        self.mouse = false;
        screen.raw(MOUSE_OFF)?;
        if full {
            screen.raw(LEAVE_OVERLAY)?;
        }
        let lent = crate::signals::lend();
        let done = as_the_shell_left_it(screen, work);
        drop(lent);
        if full {
            screen.raw(ENTER_OVERLAY)?;
        }
        self.shared.return_terminal();
        screen.resized()?;
        // The program that had the terminal may have titled it.
        self.presence.retitle();
        self.clock.mark(Cause::Input);
        done
    }

    /// Whether the report's box has the keys: a request comes first.
    pub(super) fn reviewing(&self, scene: &Scene) -> bool {
        self.review.is_some() && scene.front().is_none()
    }

    pub(super) fn review_key(&mut self, key: &Key) -> Step {
        let choice = self.review.as_mut().and_then(|review| review.key(key));
        choice.map_or(Step::Continue, Step::Report)
    }

    /// Put the box in the prompt's place, when one is open and no request
    /// waits. The rows it takes in the live region.
    pub(super) fn paint_review(&mut self, room: Room, size: Size) -> usize {
        let Some(review) = self.review.as_mut() else {
            return 0;
        };
        let painted = review.paint(room, size.height);
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        self.shared.set_box(true, false);
        self.shared.set_long(review.long());
        self.shared.set_editable(true);
        rows
    }

    /// The bytes of the draft in the box, for the pager.
    pub(super) fn review_sheet(&self) -> Option<Sheet> {
        let review = self.review.as_ref()?;
        let mut rows = vec![review.title.clone(), String::new()];
        rows.extend(review.body.lines().map(str::to_owned));
        Some(Sheet {
            name: "report",
            title: format!("report {} as it would be posted", review.id),
            rows,
        })
    }
}

/// Run `work` with raw mode, bracketed paste and the hidden cursor given
/// back, and take them again. A panic meanwhile leaves them given back.
fn as_the_shell_left_it<W: Write, T>(
    screen: &mut Inline<W>,
    work: impl FnOnce() -> T,
) -> io::Result<T> {
    screen.raw(PASTE_OFF)?;
    screen.raw(SHOW_CURSOR)?;
    crossterm::terminal::disable_raw_mode()?;
    let done = work();
    crossterm::terminal::enable_raw_mode()?;
    screen.raw(PASTE_ON)?;
    screen.raw(HIDE_CURSOR)?;
    Ok(done)
}
