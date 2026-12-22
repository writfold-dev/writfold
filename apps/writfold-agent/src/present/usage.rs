//! `/usage` on the loop's side (#961): opening the screen, its keys, what
//! the host holds for it and painting it on the alternate screen. Nothing
//! here asks the engine for anything, so nothing pressed on the screen can
//! reach an agent.
use super::{Present, Size, Step};
use crate::{
    auth::USAGE,
    cursor::HIDE_CURSOR,
    edge::ScreenKey,
    inline::{self, BEGIN, END, Inline},
    provider::{models, plan},
};
use std::io::{self, Write};
use writfold_harness_view::{
    scene::Scene,
    slash::Command,
    usage::{self, About, Reading, SignIn},
};

/// The screen while it is open.
#[derive(Debug, Default)]
pub(super) struct Open {
    reading: Reading,
    /// The bytes last painted: a frame that changed nothing writes nothing.
    painted: String,
}

/// The last request refused for the plan's limit, in the words it failed
/// with.
fn refused(scene: &Scene) -> Option<(String, u64, String)> {
    let (agent, request, words) =
        (scene.failed.iter()).rfind(|(_, _, reason)| plan::over_limit(reason))?;
    let row = scene.agents.iter().find(|row| row.agent == *agent)?;
    Some((row.name.clone(), *request, words.clone()))
}

impl Present {
    /// What the host holds for the screen.
    fn about(&self, scene: &Scene) -> About {
        let used = (scene.model.as_ref()).unwrap_or(&self.models.used);
        let model = Some(used.id.clone()).filter(|id| !id.is_empty());
        let sign_in = if self.on_plan() {
            Some(SignIn::Plan {
                page: USAGE.to_owned(),
            })
        } else {
            self.keyed.then_some(SignIn::Key)
        };
        About {
            window: models::window(&used.id),
            model,
            cut_at: self.cut_at,
            refused: self.on_plan().then(|| refused(scene)).flatten(),
            sign_in,
            unrecorded: self.record.failed(),
        }
    }

    /// Requests carry an API key, or not.
    pub fn uses_key(&mut self, keyed: bool) {
        self.keyed = keyed;
    }

    /// The record of use this terminal's sessions write to.
    pub fn records(&mut self, record: crate::usage::Record) {
        self.record = record;
    }

    /// `/usage` opens the screen; every other step is the loop's.
    pub(super) fn viewed<W: Write>(
        &mut self,
        step: Step,
        screen: &mut Inline<W>,
    ) -> io::Result<Step> {
        if step != Step::Slash(Command::Usage) {
            return Ok(step);
        }
        self.usage = Some(Open::default());
        self.shared.set_screen(true);
        screen.overlay(true)?;
        Ok(Step::Continue)
    }

    /// Give the terminal back as it was.
    fn close_usage<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        self.usage = None;
        self.shared.set_screen(false);
        screen.overlay(false)
    }

    /// A key of the screen.
    pub(super) fn usage_key<W: Write>(
        &mut self,
        key: ScreenKey,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let ScreenKey::Move(key) = key else {
            if self.usage.is_some() {
                self.close_usage(screen)?;
            }
            return Ok(Step::Continue);
        };
        let (about, room) = (self.about(scene), self.room(size));
        if let Some(open) = self.usage.as_mut() {
            let rows = usage::body(open.reading.tab(), scene, &about, room).len();
            open.reading.key(key, rows, usage::page(size.height));
        }
        Ok(Step::Continue)
    }

    /// The terminal changed size. Under the screen only its next frame is
    /// painted whole: what is under it is laid out when it closes.
    pub(super) fn resized<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        height: usize,
    ) -> io::Result<()> {
        screen.sized(height);
        match self.usage.as_mut() {
            Some(open) => {
                open.painted.clear();
                Ok(())
            }
            None => screen.resized(),
        }
    }

    /// Paint the screen if it is open: the bytes written. A request that
    /// waits for the operator closes it first, so that its box is shown.
    pub(super) fn paint_usage<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        if self.usage.is_none() {
            return Ok(None);
        }
        if !scene.asks.is_empty() {
            self.close_usage(screen)?;
            return Ok(None);
        }
        self.mouse(true, screen)?;
        let (about, room) = (self.about(scene), self.room(size));
        let Some(open) = self.usage.as_mut() else {
            return Ok(None);
        };
        let rows = usage::screen(&open.reading, scene, &about, room, size.height);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}\x1b[H");
        for (at, line) in rows.iter().enumerate() {
            if at > 0 {
                out.push_str("\r\n");
            }
            inline::row(&mut out, line, screen.theme());
        }
        out.push_str(END);
        if out == open.painted {
            return Ok(Some(0));
        }
        screen.raw(&out)?;
        let bytes = out.len();
        open.painted = out;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests;
