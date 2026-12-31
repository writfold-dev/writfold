//! `/login` on the loop's side (#1120): the screen on the alternate screen,
//! its keys, what it gives way to and what the loop tells it back. Nothing
//! pressed on it reaches an agent.
use super::{Present, Size, Step};
use crate::{
    auth::{browser, check::Checked, flow::Progress},
    cursor::HIDE_CURSOR,
    inline::{self, BEGIN, END, Inline},
    login::{Card, Dialog, LeftWindow, Move, Task},
    select::{Pane, Picking, Unit},
    surface::Outcome,
};
use std::io::{self, Write};
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{login, scene::Scene, status};

/// The screen while it is open.
pub(super) struct Open {
    dialog: Dialog,
    /// The rows last painted, and what is selected in them.
    pane: Pane,
    /// What a press on each row chooses.
    hits: Vec<Option<usize>>,
    /// The bytes last painted: a frame that changed nothing writes nothing.
    painted: String,
    /// The alternate screen is taken.
    shown: bool,
    /// The operator is done with it: the next frame gives it back.
    closed: bool,
}

impl Picking for Open {
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool {
        self.pane.press(at, unit)
    }

    fn drag(&mut self, at: (usize, usize)) {
        self.pane.drag(at, |_| 0);
    }

    fn unpick(&mut self) -> bool {
        self.pane.unpick()
    }

    fn picked(&self, measure: Measure) -> Option<String> {
        self.pane.text(measure)
    }
}

impl Present {
    /// `/login`: open the screen.
    pub fn open_login(&mut self, mut dialog: Dialog) {
        dialog.model.clone_from(&self.models.used.id);
        self.login = Some(Open {
            dialog,
            pane: Pane::default(),
            hits: Vec::new(),
            painted: String::new(),
            shown: false,
            closed: false,
        });
        self.sync_login();
    }

    fn dialog(&mut self, change: impl FnOnce(&mut Dialog)) {
        if let Some(open) = self.login.as_mut() {
            change(&mut open.dialog);
        }
        self.sync_login();
    }

    /// The providers as they are now.
    pub fn login_cards(&mut self, cards: Vec<Card>) {
        self.dialog(|dialog| dialog.set_cards(cards));
    }

    /// A flow under way has something to show.
    pub fn login_progress(&mut self, progress: &Progress) {
        self.dialog(|dialog| dialog.progress(progress));
    }

    /// The browser came back: the sign-in is being checked.
    pub fn login_checking(&mut self, base: &str) {
        self.dialog(|dialog| dialog.checking(base));
    }

    #[cfg(test)]
    pub fn login_checked(&mut self, checked: &Checked, base: &str) {
        self.login_checked_with(checked, base, Vec::new());
    }

    pub fn login_checked_with(&mut self, checked: &Checked, base: &str, windows: Vec<LeftWindow>) {
        self.dialog(|dialog| dialog.checked_with(checked, base, windows));
    }

    /// A step ended without a sign-in.
    pub fn login_failed(&mut self, why: String) {
        self.dialog(|dialog| dialog.failed(why));
    }

    /// A sign-out was made.
    pub fn login_told(&mut self, said: String) {
        self.dialog(|dialog| dialog.told(said));
    }

    /// Say a line under the prompt: the answer of `/status` and `/logout`.
    pub fn say(&mut self, text: String) {
        self.note = Some(text);
    }

    fn sync_login(&mut self) {
        let open = self.login.as_ref().filter(|open| !open.closed);
        self.local.login = open.map_or(0, |open| open.dialog.stage());
    }

    fn moved(&mut self, moved: Move) -> Step {
        let step = match moved {
            Move::Stay => Step::Continue,
            Move::Close => {
                self.close_login();
                Step::Continue
            }
            Move::Do(Task::Copy(link)) => {
                self.copy(link);
                Step::Continue
            }
            Move::Do(Task::Open(url)) => {
                // The program may take a while.
                crate::runtime::spawn_blocking(move || {
                    let _ = browser::open(&url);
                });
                Step::Continue
            }
            Move::Do(Task::Models) => {
                self.close_login();
                let line = "/model ".to_owned();
                self.load_prompt(line);
                self.ask_left();
                Step::Continue
            }
            Move::Do(task) => Step::Auth(task),
        };
        self.sync_login();
        step
    }

    /// Done with the screen: the next frame gives the terminal back.
    fn close_login(&mut self) {
        if let Some(open) = self.login.as_mut() {
            self.note = open.dialog.said();
            open.closed = true;
        }
        self.sync_login();
    }

    /// The screen gives way to a box. What is typed for it from here on
    /// reaches neither the box nor the prompt, until the box takes keys.
    fn give_way(&mut self) {
        self.owner.hush();
        self.close_login();
    }

    /// A key, a count of typed letters, or the finished key.
    pub(super) fn login_input(&mut self, outcome: &Outcome, scene: &Scene) -> Step {
        let Some(open) = self.login.as_mut().filter(|open| !open.closed) else {
            return Step::Continue;
        };
        // A failure that waited to be read: this key has read it.
        if open.dialog.failed_unseen() && !scene.asks.is_empty() {
            self.give_way();
            return Step::Continue;
        }
        let moved = match outcome.clone() {
            Outcome::Login(key) => open.dialog.key(key),
            Outcome::Masked(count) => {
                open.dialog.masked(count);
                Move::Stay
            }
            Outcome::Entered(text) => open.dialog.entered(text),
            _ => Move::Stay,
        };
        self.moved(moved)
    }

    /// A press on the screen: the row it names is chosen.
    pub(super) fn click_login(&mut self, row: u16) -> Step {
        let Some(open) = self.login.as_mut().filter(|open| !open.closed) else {
            return Step::Continue;
        };
        let hit = open.hits.get(usize::from(row)).copied().flatten();
        let moved = hit.map_or(Move::Stay, |at| open.dialog.choose(at));
        self.moved(moved)
    }

    /// The terminal changed size: under `/login` only its next frame is
    /// painted whole, as under `/usage`.
    pub(super) fn relaid<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        height: usize,
    ) -> io::Result<()> {
        let Some(open) = self.login.as_mut() else {
            return self.resized(screen, height);
        };
        open.painted.clear();
        self.out_sized(screen, height);
        Ok(())
    }

    /// Paint `/login`, `/usage`, `/show-plan` or `/mode`, whichever is open: the bytes written.
    pub(super) fn paint_screens<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        match self.paint_login(screen, scene, size)? {
            Some(bytes) => Ok(Some(bytes)),
            None => match self.paint_usage(screen, scene, size)? {
                Some(bytes) => Ok(Some(bytes)),
                None => match self.paint_plan(screen, scene, size)? {
                    Some(bytes) => Ok(Some(bytes)),
                    None => self.paint_modes(screen, scene, size),
                },
            },
        }
    }

    /// Paint the screen if it is open: the bytes written. A request that
    /// waits for the operator closes it, unless a sign-in is under way.
    fn paint_login<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        let asker = scene.front().map(|ask| scene.name(ask.agent));
        let Some(open) = self.login.as_mut() else {
            return Ok(None);
        };
        if asker.is_some() && !open.closed && !open.dialog.busy() {
            self.give_way();
        }
        let opening = {
            let Some(open) = self.login.as_mut() else {
                return Ok(None);
            };
            if open.closed {
                let shown = open.shown;
                self.login = None;
                if shown {
                    self.out_overlay(screen, false)?;
                }
                return Ok(None);
            }
            let opening = !open.shown;
            open.shown = true;
            open.dialog.waiting(asker);
            opening
        };
        if opening {
            self.out_overlay(screen, true)?;
        }
        self.mouse(true, screen)?;
        let room = self.room(size);
        let copying = self.hand.word();
        let Some(open) = self.login.as_mut() else {
            return Ok(None);
        };
        let page = open.dialog.page();
        let mut laid = login::screen(&page, open.dialog.focus(), room, size.height);
        open.hits = std::mem::take(&mut laid.hits);
        open.pane
            .painted(laid.rows.clone(), (0, laid.rows.len()), 0);
        if let (Some(copying), Some(keys)) = (copying, laid.rows.last_mut()) {
            *keys = status::copy_row(&copying, ("", Some(keys.text.trim())), room);
        }
        let mut out = format!("{BEGIN}{HIDE_CURSOR}\x1b[H");
        for (at, line) in laid.rows.iter().enumerate() {
            if at > 0 {
                out.push_str("\r\n");
            }
            inline::row(&mut out, line, Some(room.width), screen.theme());
            if let Some(cells) = open.pane.cells(at, room.measure) {
                inline::reverse(
                    &mut out,
                    line,
                    &cells,
                    Some(room.width),
                    (screen.theme(), room.measure),
                );
            }
        }
        out.push_str(END);
        if out == open.painted {
            return Ok(Some(0));
        }
        open.painted = out.clone();
        let bytes = self.out_overlay_frame(screen, out)?;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests;
