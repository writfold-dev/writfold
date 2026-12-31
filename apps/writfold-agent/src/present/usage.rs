//! `/usage` on the loop's side (#961): opening the screen, its keys, what
//! the host holds for it and painting it on the alternate screen. Nothing
//! here asks the engine for anything, so nothing pressed on the screen can
//! reach an agent.
mod providers;

use super::{Present, Size, Step};
use crate::{
    auth::USAGE,
    cursor::HIDE_CURSOR,
    edge::ScreenKey,
    inline::{self, BEGIN, END, Inline},
    provider::plan,
    providers::models,
    select::{Pane, Picking, Unit},
    wake::{Bell, channel},
};
use std::{
    io::{self, Write},
    sync::mpsc::{Receiver, TryRecvError},
};
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{
    clock::Cause,
    scene::Scene,
    slash::Command,
    usage::{self, About, Cells, Key, Reading, SignIn},
};

/// The screen while it is open.
#[derive(Debug, Default)]
pub(super) struct Open {
    reading: Reading,
    /// The body last painted, and what is selected in it.
    pane: Pane,
    /// The bytes last painted: a frame that changed nothing writes nothing.
    painted: String,
    /// The operator's seconds east of UTC, asked when the screen opens.
    zone: i64,
    /// The record of use, once it is read.
    record: usage::Record,
    /// The read, while it runs off this thread.
    reading_record: Option<Receiver<usage::Record>>,
}

impl Open {
    fn new(record: crate::usage::Record, wake: &Bell) -> Self {
        // A record that is off has no file to read.
        if !record.keeps() {
            return Open {
                zone: crate::usage::day::zone(crate::auth::now()),
                record: record.shown(),
                ..Open::default()
            };
        }
        let (send, receive) = channel(wake);
        // A screen closed before the read ends hears nothing: no harm.
        crate::runtime::spawn_blocking(move || drop(send.send(record.shown())));
        Open {
            zone: crate::usage::day::zone(crate::auth::now()),
            reading_record: Some(receive),
            ..Open::default()
        }
    }

    /// Take the record if its read has ended: whether it just did.
    fn heard(&mut self) -> bool {
        let Some(from) = &self.reading_record else {
            return false;
        };
        match from.try_recv() {
            Ok(record) => self.record = record,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.record = usage::Record::Unreadable("the read stopped".to_owned());
            }
        }
        self.reading_record = None;
        true
    }
}

impl Picking for Open {
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool {
        self.pane.press(at, unit)
    }

    fn drag(&mut self, at: (usize, usize)) {
        let (reading, total, page) = (&mut self.reading, self.pane.rows().len(), self.pane.page());
        self.pane.drag(at, |up| {
            let key = if up { Key::Up } else { Key::Down };
            reading.key(key, total, page);
            reading.window(total, page).0
        });
    }

    fn unpick(&mut self) -> bool {
        self.pane.unpick()
    }

    fn picked(&self, measure: Measure) -> Option<String> {
        self.pane.text(measure)
    }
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
    fn about(&self, scene: &Scene, cells: Cells) -> About {
        let used = (scene.model.as_ref()).unwrap_or(&self.models.used);
        let model = Some(used.id.clone()).filter(|id| !id.is_empty());
        let session_row = crate::providers::for_model(None, &used.id);
        let sign_in = if self.on_plan() {
            Some(SignIn::Plan {
                page: USAGE.to_owned(),
            })
        } else {
            self.keyed.then_some(SignIn::Key)
        };
        let record =
            (self.usage.as_ref()).map_or_else(Default::default, |open| open.record.clone());
        let today_providers = match &record {
            usage::Record::Read(past) => past.today_providers.clone(),
            _ => Vec::new(),
        };
        let providers = providers::provider_blocks(self, scene, session_row.id);
        About {
            provider: session_row.name,
            window: models::window(&used.id),
            model,
            cut_at: self.cut_at,
            refused: self.on_plan().then(|| refused(scene)).flatten(),
            sign_in,
            codex: self.left(),
            providers,
            today_providers,
            unrecorded: self.record.failed(),
            record,
            cells,
            now: crate::auth::now(),
            zone: self.usage.as_ref().map_or(0, |open| open.zone),
            key_page: crate::provider::key_page().map(str::to_owned),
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

    /// The session's way of asking what is left on a plan.
    pub fn asks_codex(&mut self, codex: crate::usage::codex::Codex) {
        // The status line says times and starts no program to paint.
        crate::usage::day::learn_zone();
        self.providers.codex = codex;
        self.providers.codex.wake = self.wake.clone();
    }

    /// The account Writfold is signed in to.
    pub fn signed_in_as(&mut self, address: Option<String>) {
        self.providers.own = address;
    }

    /// What asking Codex came to so far: none when it is not asked.
    fn left(&self) -> Option<usage::FromCodex> {
        let asked = self.on_plan() && self.providers.codex.on();
        asked.then(|| usage::FromCodex {
            stated: self.providers.codex.stated(),
            answer: self
                .providers
                .codex
                .kept()
                .map(|kept| (kept.at, kept.answer)),
            asking: self.providers.codex.asking(),
            own: self.providers.own.clone().map(usage::asked::Account),
        })
    }

    /// Ask what is left, on a plan and on every signed-in provider with a
    /// quota endpoint.
    pub(super) fn ask_left(&self) {
        if self.on_plan() {
            self.providers.codex.ask();
        }
        self.providers.quotas.ask_all();
    }

    /// `/usage` opens the screen; every other step is the loop's.
    pub(super) fn viewed<W: Write>(
        &mut self,
        step: Step,
        screen: &mut Inline<W>,
    ) -> io::Result<Step> {
        if step == Step::Slash(Command::ShowPlan) {
            self.show_plan(screen)?;
            return Ok(Step::Continue);
        }
        if step != Step::Slash(Command::Usage) {
            return Ok(step);
        }
        self.ask_left();
        self.usage = Some(Open::new(self.record.clone(), &self.wake));
        self.local.screen = true;
        self.out_overlay(screen, true)?;
        Ok(Step::Continue)
    }

    /// Give the terminal back as it was.
    fn close_usage<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        self.usage = None;
        self.local.screen = false;
        self.out_overlay(screen, false)
    }

    /// A key of the screen.
    pub(super) fn usage_key<W: Write>(
        &mut self,
        key: ScreenKey,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let key = match key {
            ScreenKey::Move(key) | ScreenKey::Wheel(key) => key,
            ScreenKey::Take | ScreenKey::Current => return Ok(Step::Continue),
            ScreenKey::Again => {
                self.ask_left();
                self.clock.mark(Cause::Input);
                return Ok(Step::Continue);
            }
            ScreenKey::Close => {
                if self.usage.is_some() {
                    self.close_usage(screen)?;
                }
                return Ok(Step::Continue);
            }
        };
        let about = self.about(scene, screen.theme().cells());
        let room = self.room(size);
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
        self.out_sized(screen, height);
        if let Some(open) = self.plan.as_mut() {
            open.resized();
            return Ok(());
        }
        if let Some(open) = self.modes.as_mut() {
            open.resized();
            return Ok(());
        }
        match self.usage.as_mut() {
            Some(open) => {
                open.painted.clear();
                Ok(())
            }
            None => self.out_resized(screen),
        }
    }

    /// A read of the record that has ended is a reason to paint.
    pub(super) fn hear_record(&mut self) {
        // An answer of Codex's is for the status line too.
        let answers = self.providers.codex.answers();
        if std::mem::replace(&mut self.providers.heard_left, answers) != answers {
            self.clock.mark(Cause::Stream);
        }
        let q_answers = self.providers.quotas.answers();
        if std::mem::replace(&mut self.providers.heard_quotas, q_answers) != q_answers {
            self.clock.mark(Cause::Stream);
        }
        if self.usage.as_mut().is_some_and(Open::heard) {
            self.clock.mark(Cause::Stream);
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
        let about = self.about(scene, screen.theme().cells());
        let room = self.room(size);
        let copying = self.hand.word();
        let Some(open) = self.usage.as_mut() else {
            return Ok(None);
        };
        let copying = copying.as_ref();
        let rows = usage::screen(&open.reading, scene, &about, room, size.height, copying);
        let body = usage::body(open.reading.tab(), scene, &about, room);
        let page = usage::page(size.height);
        let (top, _) = open.reading.window(body.len(), page);
        // The tabs and the rule are above the body.
        open.pane.painted(body, (2, page), top);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}\x1b[H");
        for (at, line) in rows.iter().enumerate() {
            if at > 0 {
                out.push_str("\r\n");
            }
            inline::row(&mut out, line, Some(room.width), screen.theme());
            let shown = at.checked_sub(2).filter(|shown| *shown < page);
            let index = shown.map(|shown| top.saturating_add(shown));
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

/// Background remaining-quota cache across all signed-in providers (#1124, #1126).
pub(crate) fn asks_quotas(present: &mut Present, quotas: crate::usage::quotas::Quotas) {
    crate::usage::day::learn_zone();
    present.providers.quotas = quotas;
    present.providers.quotas.wake = present.wake.clone();
}

/// Tightest Codex standing for the grouped `/model` heading (#1124).
pub(crate) fn codex_standing(present: &Present, now: u64, zone: i64) -> Option<usage::Standing> {
    if !present.on_plan() {
        return None;
    }
    let (at, said) = present.providers.codex.stated()?;
    usage::standing(&said.windows, at, now, zone)
}

#[cfg(test)]
mod tests;
