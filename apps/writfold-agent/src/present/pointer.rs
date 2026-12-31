//! The mouse: when it is reported, and what a press means.
use super::{Pager, Present, Size, Step, modes, plan, sign_in, usage};
use crate::wake::channel;
use crate::{
    clipboard::{self, Went},
    edge::{Page as Key, ScreenKey},
    full::Page,
    inline::Inline,
    select::{Picking, Unit},
    surface::Outcome,
    terminal::{DRAG_ON, MOUSE_OFF, MOUSE_ON},
};
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use writfold_harness_view::{
    clock::Cause,
    live::Composer,
    picker::Key as PickKey,
    scene::Scene,
    status::{Copying, Picked},
    usage::Key as Screen,
};

/// Two presses this close are a double press.
const AGAIN: Duration = Duration::from_millis(400);
/// How long the word that something was copied stays.
const SAID: Duration = Duration::from_secs(3);

/// The mouse button's and the clipboard's side of the presenter.
#[derive(Default)]
pub(super) struct Hand {
    /// The last press: when, where, and how many in a row.
    last: Option<(Instant, (u16, u16), u8)>,
    /// What is selected while the button is held.
    selecting: Option<Picked>,
    /// The copy under way, and how much it holds.
    copying: Option<(Receiver<Went>, Picked)>,
    /// How the last one went, and when that was known.
    pub(super) said: Option<(Instant, Copying)>,
}

impl Hand {
    /// What the status box says in the place of what the session does.
    pub fn word(&self) -> Option<Copying> {
        (self.selecting.map(Copying::Selecting))
            .or_else(|| self.said.as_ref().map(|(_, word)| word.clone()))
    }

    /// What a press here, read at `now`, takes: the second in a row a word,
    /// the third a line.
    fn press(&mut self, at: (u16, u16), now: Instant) -> Unit {
        let count = match self.last {
            Some((when, place, count))
                if place == at && now.saturating_duration_since(when) < AGAIN =>
            {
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

/// Whether an input is a key that ends a selection: not the mouse's own, and
/// not one that only scrolls.
fn ends(outcome: &Outcome) -> bool {
    !matches!(
        outcome,
        Outcome::Click(..)
            | Outcome::Drag { .. }
            | Outcome::Release
            | Outcome::Copy
            | Outcome::Unpick
            | Outcome::Resized
            | Outcome::Scroll(..)
            | Outcome::Page(
                Key::Up
                    | Key::Down
                    | Key::Back
                    | Key::Forward
                    | Key::Top
                    | Key::Bottom
                    | Key::PrevPrompt
                    | Key::NextPrompt
            )
            | Outcome::Screen(ScreenKey::Move(
                Screen::Up
                    | Screen::Down
                    | Screen::PageUp
                    | Screen::PageDown
                    | Screen::Top
                    | Screen::Bottom
            ))
    )
}

/// The screens of their own, but for a sign-in.
type Screens<'a> = (
    &'a mut Option<usage::Open>,
    &'a mut Option<modes::Open>,
    &'a mut Option<plan::Open>,
);

/// What the mouse selects in now: the view on top.
fn picking<'a>(
    login: &'a mut Option<sign_in::Open>,
    (usage, modes, plan): Screens<'a>,
    pager: &'a mut Option<Pager>,
    full: &'a mut Page,
) -> &'a mut dyn Picking {
    if let Some(open) = login {
        return open;
    }
    if let Some(open) = modes {
        return open;
    }
    // The pager over a plan is what the mouse is on.
    if let Some(open) = plan
        && pager.is_none()
    {
        return open;
    }
    match (usage, pager) {
        (Some(open), _) => open,
        (None, Some(pager)) => pager,
        (None, None) => full,
    }
}

impl Present {
    fn on_full(&self) -> bool {
        self.login.is_none()
            && self.usage.is_none()
            && self.modes.is_none()
            && self.plan.is_none()
            && self.pager.is_none()
    }

    /// A press on a row of the screen: an agent row focuses, opens or
    /// returns. Only where a screen row names a row of the region: always
    /// on an opened agent's screen, whose chrome is fixed at the bottom,
    /// and inline once what was written fills the screen.
    pub(super) fn click<W: Write>(
        &mut self,
        ((column, row), (read, came_ms)): ((u16, u16), (Instant, u64)),
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let sticky_hit = if self.on_full() {
            screen
                .full
                .as_mut()
                .is_some_and(|f| f.click_sticky(row.into()))
        } else if self.opened().is_none() && self.login.is_none() {
            self.pager
                .as_mut()
                .is_some_and(|p| p.click_sticky(row.into()))
        } else {
            false
        };
        if sticky_hit {
            (self.page_key, self.hand.selecting) = (true, None);
            return Ok(Step::Continue);
        }
        if let Some(full) = screen.full.as_mut() {
            let unit = self.hand.press((column, row), read);
            let on_full = self.on_full();
            let picked = if on_full {
                let composer = &self.composer;
                full.press((row.into(), column.into()), unit).then(|| {
                    full.picked_with_meta(&|i| composer.open_row(i), &|i| composer.open_meta(i))
                })
            } else {
                let target = picking(
                    &mut self.login,
                    (&mut self.usage, &mut self.modes, &mut self.plan),
                    &mut self.pager,
                    full,
                );
                target
                    .press((row.into(), column.into()), unit)
                    .then(|| target.picked(self.measure))
            };
            if let Some(picked) = picked {
                self.hand.selecting = picked.map(|text| Picked::of(&text));
                return Ok(Step::Continue);
            }
        }
        if self.login.is_some() {
            return Ok(self.click_login(row));
        }
        if self.usage.is_some() || self.modes.is_some() {
            return Ok(Step::Continue);
        }
        if let Some(step) = self.click_choice((row, came_ms), screen, scene) {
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
        // The output pager shows no agent row.
        let hit = hit.filter(|_| self.pager.is_none() || self.opened().is_some());
        let Some(agent) = hit else {
            return Ok(Step::Continue);
        };
        let was = self.picker.mode;
        self.picker.key(PickKey::Click(agent), &Self::roster(scene));
        self.crossed(was, screen)?;
        self.reader.move_picker(self.picker.mode);
        self.owner.press(
            came_ms,
            self.picker.mode != writfold_harness_view::picker::Mode::Off,
        );
        Ok(Step::Continue)
    }

    /// The window, the selection and the clipboard (#873, #953).
    pub(super) fn pointed<W: Write>(&mut self, what: &Outcome, screen: &mut Inline<W>) {
        let Some(full) = screen.full.as_mut() else {
            return;
        };
        if let Outcome::Scroll(by) = what {
            let screens = self.usage.is_some() || self.modes.is_some();
            if self.pager.is_none() && !screens && self.login.is_none() {
                full.scroll(*by);
            }
            return;
        }
        let on_full = self.on_full();
        let composer = &self.composer;
        let read_picked = |full: &Page| {
            full.picked_with_meta(&|i| composer.open_row(i), &|i| composer.open_meta(i))
        };
        let mut take = None;
        if on_full {
            match what {
                Outcome::Drag { column, row } => {
                    full.drag(((*row).into(), (*column).into()));
                    self.hand.selecting = read_picked(full).map(|text| Picked::of(&text));
                }
                Outcome::Release | Outcome::Copy => {
                    take = read_picked(full);
                    self.hand.selecting = None;
                    if *what == Outcome::Copy {
                        full.unpick();
                    }
                }
                Outcome::Unpick => {
                    full.unpick();
                    self.hand.selecting = None;
                }
                _ => {}
            }
        } else {
            let target = picking(
                &mut self.login,
                (&mut self.usage, &mut self.modes, &mut self.plan),
                &mut self.pager,
                full,
            );
            match what {
                Outcome::Drag { column, row } => {
                    target.drag(((*row).into(), (*column).into()));
                    self.hand.selecting = target.picked(self.measure).map(|text| Picked::of(&text));
                }
                Outcome::Release | Outcome::Copy => {
                    take = target.picked(self.measure);
                    self.hand.selecting = None;
                    if *what == Outcome::Copy {
                        target.unpick();
                    }
                }
                Outcome::Unpick => {
                    target.unpick();
                    self.hand.selecting = None;
                }
                _ => {}
            }
        }
        self.local.picked = read_picked(full).is_some();
        if let Some(text) = take {
            self.copy(text);
        }
    }

    /// A key ends the selection, and the word that a copy failed.
    pub(super) fn typed<W: Write>(&mut self, outcome: &Outcome, screen: &mut Inline<W>) {
        if !ends(outcome) {
            return;
        }
        self.hand.selecting = None;
        if matches!(self.hand.said, Some((_, Copying::Failed(_)))) {
            self.hand.said = None;
        }
        if let Some(pager) = self.pager.as_mut() {
            pager.unpick();
        }
        if let Some(open) = self.usage.as_mut() {
            open.unpick();
        }
        if let Some(open) = self.modes.as_mut() {
            open.unpick();
        }
        if let Some(open) = self.login.as_mut() {
            open.unpick();
        }
        if let Some(full) = screen.full.as_mut() {
            full.unpick();
            self.local.picked = false;
        }
    }

    /// Copy on a thread of its own: the program may take a while. The text
    /// goes to it and nowhere else.
    pub(super) fn copy(&mut self, text: String) {
        let (to, from) = channel(&self.wake);
        let picked = Picked::of(&text);
        crate::runtime::spawn_blocking(move || {
            let clip = clipboard::clip(std::env::var_os("PATH").as_deref(), Path::new("/"));
            let ways = clipboard::ways(
                |name| std::env::var_os(name).is_some_and(|value| !value.is_empty()),
                cfg!(target_os = "macos"),
                &clip,
            );
            // The loop may have ended: then no one waits for the word.
            to.send(clipboard::copy(&ways, &text)).ok();
        });
        self.hand.copying = Some((from, picked));
        self.hand.said = None;
    }

    /// How long the word on a copy still stands, if it goes by itself.
    pub(super) fn said_for(&self) -> Option<Duration> {
        let (when, word) = self.hand.said.as_ref()?;
        let goes = !matches!(word, Copying::Failed(_));
        goes.then(|| SAID.saturating_sub(when.elapsed()))
    }

    /// Say how a copy went: for a while, and a failure until the next key.
    pub fn copied<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        if (self.hand.said.as_ref()).is_some_and(|(when, word)| {
            !matches!(word, Copying::Failed(_)) && when.elapsed() >= SAID
        }) {
            self.hand.said = None;
            self.page_key = true;
            self.clock.mark(Cause::Input);
        }
        let Some((from, picked)) = &self.hand.copying else {
            return Ok(());
        };
        let Ok(went) = from.try_recv() else {
            return Ok(());
        };
        let (word, bytes) = match went {
            Went::Taken(program) => (Copying::Copied(*picked, program), None),
            Went::Sent(bytes) => (Copying::Sent(*picked), bytes),
            Went::Failed(why) => (Copying::Failed(why), None),
        };
        self.hand.copying = None;
        // In the status line: a row more would move the text under the
        // pointer.
        self.hand.said = Some((Instant::now(), word));
        self.page_key = true;
        self.clock.mark(Cause::Input);
        bytes.map_or(Ok(()), |bytes| self.out_copy(screen, bytes))
    }

    /// Follow the terminal's size, as each frame is given it: the word that
    /// it changed can come before the new size or after it. At another width
    /// every row is laid out again: the full screen keeps them, where the
    /// shell's scrollback had them for good.
    pub(super) fn follow_size<W: Write>(&mut self, screen: &mut Inline<W>, size: Size) {
        self.out_size(screen, size);
        let now = (size.width, size.height);
        let Some(full) = screen.full.as_mut().filter(|_| self.laid != now) else {
            return;
        };
        let was = std::mem::replace(&mut self.laid, now);
        full.sized(size.height);
        if was.0 != size.width {
            let composer = &self.composer;
            let saved =
                full.capture_for_resize(&|i| composer.open_row(i), &|i| composer.open_meta(i));
            full.forget_keeping_place(saved);
            if let Some(writer) = &self.writer {
                writer.forget_full();
            }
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
        self.out_mouse(
            screen,
            match (want, full) {
                (true, true) => DRAG_ON,
                (true, false) => MOUSE_ON,
                (false, _) => MOUSE_OFF,
            },
        )
    }
}

#[cfg(test)]
mod tests;
