//! `/mode` on the loop's side (#1435): the screen over the engine's answer,
//! its keys and its frame. The one event a key of it can make is a switch of
//! mode, the same as `/mode NAME`.
use super::{Present, Size, Step};
use crate::{
    cursor::HIDE_CURSOR,
    edge::ScreenKey,
    inline::{self, BEGIN, END, Inline},
    select::{Pane, Picking, Unit},
};
use std::io::{self, Write};
use writfold_harness::event::ModesShown;
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{
    clock::Cause,
    modes::{self, Choosing, Here},
    scene::Scene,
    slash::Command,
    usage::Key,
};

/// The screen from `/mode` until it is left.
#[derive(Debug, Default)]
pub(super) struct Open {
    /// The engine's answer, once it came.
    shown: Option<ModesShown>,
    /// Where the operator is, from the first frame on.
    choosing: Option<Choosing>,
    pane: Pane,
    /// The table's rows and the page they had, at the last frame.
    painted_rows: (usize, usize),
    /// The bytes last painted: a frame that changed nothing writes nothing.
    painted: String,
}

impl Open {
    pub(super) fn resized(&mut self) {
        self.painted.clear();
    }
}

impl Picking for Open {
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool {
        self.pane.press(at, unit)
    }

    fn drag(&mut self, at: (usize, usize)) {
        let choosing = &mut self.choosing;
        let (total, page) = self.painted_rows;
        let mut top = self.pane.top();
        self.pane.drag(at, |up| {
            let key = if up { Key::Up } else { Key::Down };
            if let Some(choosing) = choosing.as_mut() {
                choosing.wheel(key, total, page);
            }
            top = match up {
                true => top.saturating_sub(1),
                false => top.saturating_add(1).min(total.saturating_sub(page)),
            };
            top
        });
    }

    fn unpick(&mut self) -> bool {
        self.pane.unpick()
    }

    fn picked(&self, measure: Measure) -> Option<String> {
        self.pane.text(measure)
    }
}

fn here(scene: &Scene) -> Here {
    Here {
        mode: scene.mode_in_force(),
        ceiling: scene.mode_ceiling(),
    }
}

impl Present {
    /// `/mode` was typed: the next answer of the engine's is shown.
    pub(crate) fn ask_modes(&mut self) {
        self.modes = Some(Open::default());
    }

    /// The engine's answer. One nobody asked for opens nothing.
    pub(super) fn modes_said(&mut self, shown: &ModesShown) {
        if let Some(open) = self.modes.as_mut() {
            open.shown = Some(shown.clone());
            self.clock.mark(Cause::Stream);
        }
    }

    fn close_modes<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        self.modes = None;
        self.local.screen = false;
        self.out_overlay(screen, false)
    }

    /// A key of the screen.
    pub(super) fn modes_key<W: Write>(
        &mut self,
        key: ScreenKey,
        screen: &mut Inline<W>,
        scene: &Scene,
    ) -> io::Result<Step> {
        let Some(open) = self.modes.as_mut() else {
            return Ok(Step::Continue);
        };
        let (total, page) = open.painted_rows;
        let taken = match (key, open.choosing.as_mut()) {
            (ScreenKey::Move(key), Some(choosing)) => {
                choosing.key(key, total, page);
                return Ok(Step::Continue);
            }
            (ScreenKey::Wheel(key), Some(choosing)) => {
                choosing.wheel(key, total, page);
                return Ok(Step::Continue);
            }
            (ScreenKey::Take, Some(choosing)) => match choosing.taken(here(scene)) {
                Some(mode) => Some(mode),
                None => return Ok(Step::Continue),
            },
            (ScreenKey::Again | ScreenKey::Current, _) => return Ok(Step::Continue),
            (ScreenKey::Close, _) | (_, None) => None,
        };
        self.close_modes(screen)?;
        Ok(taken.map_or(Step::Continue, |mode| {
            Step::Slash(Command::Mode(Some(mode)))
        }))
    }

    /// Paint the screen if it is open and answered: the bytes written. A
    /// request that waits for the operator closes it first.
    pub(super) fn paint_modes<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        if self.modes.as_ref().is_none_or(|open| open.shown.is_none()) {
            return Ok(None);
        }
        if !scene.asks.is_empty() {
            self.close_modes(screen)?;
            return Ok(None);
        }
        let first = self
            .modes
            .as_ref()
            .is_some_and(|open| open.choosing.is_none());
        if first {
            self.local.screen = true;
            self.out_overlay(screen, true)?;
        }
        self.mouse(true, screen)?;
        let room = self.room(size);
        let copying = self.hand.word();
        let Some(open) = self.modes.as_mut() else {
            return Ok(None);
        };
        let Some(shown) = &open.shown else {
            return Ok(None);
        };
        let here = here(scene);
        let choosing = *open.choosing.get_or_insert_with(|| Choosing::on(here.mode));
        let laid = modes::screen(&choosing, shown, here, room, size.height, copying.as_ref());
        open.painted_rows = (laid.body.len(), laid.page);
        let (from, page, top) = (laid.from, laid.page, laid.top);
        open.pane.painted(laid.body, (from, page), top);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}\x1b[H");
        for (at, line) in laid.rows.iter().enumerate() {
            if at > 0 {
                out.push_str("\r\n");
            }
            inline::row(&mut out, line, Some(room.width), screen.theme());
            let row = at.checked_sub(from).filter(|row| *row < page);
            let index = row.map(|row| top.saturating_add(row));
            if let Some(cells) = index.and_then(|index| open.pane.cells(index, room.measure)) {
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
