//! The report draft's box on the loop's side (#890): it takes the prompt's
//! place while no request waits and it has the keyboard.
use super::{Present, Size, Step};
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    inline::Inline,
    look::Sheet,
    terminal::{ENTER_OVERLAY, LEAVE_OVERLAY, MOUSE_OFF, PASTE_OFF, PASTE_ON},
};
use std::io::{self, Write};
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    clock::Cause, decide::Key, line::Line, review_box::Review, scene::Scene,
};

impl Present {
    pub fn show_review(&mut self, review: Review) {
        self.review = Some(review);
        self.ask.review = self.ask.opened();
    }

    /// The box, taken away: it was answered.
    pub fn close_review(&mut self) -> Option<Review> {
        self.no_box();
        self.reader_wake.set_editable(false);
        self.review.take()
    }

    /// The draft in the box, by its ID.
    pub fn reviewed(&self) -> Option<&str> {
        self.review.as_ref().map(|review| review.id.as_str())
    }

    /// Lend the terminal to `work`, with the input and writer threads parked,
    /// and paint everything again after (#1794).
    pub fn lend<W: Write, T>(
        &mut self,
        screen: &mut Inline<W>,
        work: impl FnOnce() -> T,
    ) -> io::Result<T> {
        if !self.reader_wake.take_terminal() {
            return Err(io::Error::other("the terminal's input did not stop"));
        }
        let full = screen.full.is_some();
        let kitty = crate::terminal::kitty_active();
        // The next frame turns the mouse on again.
        self.mouse = false;
        let done = if let Some(writer) = &self.writer {
            let mut pre = vec![MOUSE_OFF.to_owned()];
            if kitty {
                pre.push(crate::terminal::KITTY_OFF.to_owned());
            }
            if full {
                pre.push(LEAVE_OVERLAY.to_owned());
            }
            pre.push(PASTE_OFF.to_owned());
            pre.push(SHOW_CURSOR.to_owned());
            writer.pause_with(pre);
            let lent = crate::signals::lend();
            crossterm::terminal::disable_raw_mode()?;
            let ran = work();
            let reenabled = crossterm::terminal::enable_raw_mode();
            drop(lent);
            let mut post = Vec::new();
            if full {
                post.push(ENTER_OVERLAY.to_owned());
            }
            if kitty {
                post.push(crate::terminal::KITTY_ON.to_owned());
            }
            post.push(PASTE_ON.to_owned());
            post.push(HIDE_CURSOR.to_owned());
            writer.resume_with(post);
            if let Some(full) = screen.full.as_mut() {
                full.repaint();
            }
            reenabled.map(|()| ran)
        } else {
            screen.raw(MOUSE_OFF)?;
            if kitty {
                screen.raw(crate::terminal::KITTY_OFF)?;
            }
            if full {
                screen.raw(LEAVE_OVERLAY)?;
            }
            let lent = crate::signals::lend();
            let ran = as_the_shell_left_it(screen, work);
            drop(lent);
            if full {
                screen.raw(ENTER_OVERLAY)?;
            }
            if kitty {
                screen.raw(crate::terminal::KITTY_ON)?;
            }
            screen.resized()?;
            ran
        };
        self.reader_wake.return_terminal();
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

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_review(
        &mut self,
        (room, size): (Room, Size),
        holds: bool,
    ) -> Option<Vec<Line>> {
        let review = self.review.as_mut()?;
        let painted = review.paint(room, size.height, holds);
        self.local.long = review.long();
        self.reader_wake.set_editable(true);
        Some(painted.lines)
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
