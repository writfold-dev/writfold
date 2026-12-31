//! The terminal of a real session (#454): the demo's surface (prompt,
//! footer, pager, picker) over a live engine. Typing never waits on the
//! model: the engine runs on the worker's thread and this loop only sends
//! it the operator's events and draws what comes back. A prompt typed
//! while a turn runs is held by the engine's own prompt site, as in the
//! demo; Esc stops the request in flight and the turn.
use super::models::model_event;
use super::{
    Live, Make, Msg, looks::Looks, models::Catalogue, offer::FirstStart, report, reports::Reports,
    sessions::Earlier, signin::SignIn,
};
use crate::{
    edge::{self, Input},
    inline::Inline,
    present::{Present, Size, Step, after},
    session::Where,
    terminal::Terminal,
    theme::Theme,
    wake::Bell,
};
use sleep::sleep;
use starting::Starting;
use std::io::{self, Sink, Write};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use writfold_harness::{
    event::{Event, Mode, ModelChoice},
    id::AgentId,
};
use writfold_harness_view::{
    clock::Cause,
    decide::escape,
    scene::Scene,
    slash::Command,
    status::{Fields, News, Pay, Place},
};

mod asked;
mod events;
mod modes;
mod sleep;
mod starting;
use asked::{Workers, heard, stop};

pub(crate) use events::answer_event;
use events::{act, open_next};

/// What the operator chose when the loop ended.
enum Next {
    Leave,
    /// End this session as leaving does, and open that one: a new one, or an
    /// earlier one on the run it was on.
    Open(Opening),
}

pub(super) struct Opening {
    pub(super) session: String,
    pub(super) run: Option<String>,
    pub(super) model: ModelChoice,
    /// A mode may add questions, and starting over must not remove them.
    pub(super) confirm: bool,
}

/// How a model is made for a session's thread.
type Maker<'a> = &'a dyn Fn(ModelChoice) -> Make;

fn screen_of(at: &Where) -> crate::roots::Screen {
    at.settings.as_ref().map_or_else(
        || crate::standings::screen(std::env::home_dir().as_deref()),
        |s| s.screen(),
    )
}

/// Run live sessions in this terminal, one after another, until the
/// operator leaves.
pub fn play(
    at: Where,
    make: Maker<'_>,
    limit: u64,
    (model, ids): (ModelChoice, Vec<String>),
    (source, record, replayed, reported): (
        crate::auth::Source,
        crate::usage::Record,
        bool,
        crate::providers::reported::Reported,
    ),
) -> io::Result<u8> {
    // A session that cannot start says so on a plain terminal.
    let wake = Bell::default();
    let live = Live::spawn(at.clone(), make(model.clone()), limit, &wake)?;
    // Asked first: a signal must not find the terminal taken and no watch.
    crate::signals::watch();
    let term = Terminal::enter()?;
    let light = screen_of(&at).light;
    let theme = Theme::detect().on_paper(light);
    // Shadow surface on the owner thread holds layout/selection state only;
    // the dedicated writer thread owns `io::stdout()` for every terminal byte (#1794).
    let mut screen = Inline::with_theme(io::sink(), theme);
    let mut table = Table {
        term: &term,
        screen: &mut screen,
        limit,
        ids,
        source,
        replayed,
        record,
        reported,
        before: None,
        last: None,
        waits: None,
        wake,
    };
    let played = table.sessions((at, live, model), make);
    let (last, waits) = (table.last.take(), table.waits.take());
    term.leave();
    let code = played?;
    if let Some(session) = last {
        // The full screen is gone with what was on it.
        writeln!(
            io::stdout(),
            "session {session} · writfold --resume {session}"
        )?;
    }
    if let Some(line) = waits {
        writeln!(io::stdout(), "{line}")?;
    }
    Ok(code)
}

/// What every session of this terminal shares.
struct Table<'a> {
    term: &'a Terminal,
    screen: &'a mut Inline<Sink>,
    limit: u64,
    ids: Vec<String>,
    source: crate::auth::Source,
    /// The provider's answers come from a recording: no sign-in is needed.
    replayed: bool,
    /// The record of use, for what `/usage` says of it.
    record: crate::usage::Record,
    /// What the provider said of the models' own efforts.
    reported: crate::providers::reported::Reported,
    /// The session `/new` just left, for the first rows of the next.
    before: Option<String>,
    /// The session that was open when the operator left the full screen.
    last: Option<String>,
    /// The report drafts that waited when the operator left (#889).
    waits: Option<String>,
    /// What wakes the loop.
    wake: Bell,
}

impl Table<'_> {
    fn sessions(
        &mut self,
        (mut at, mut live, mut model): (Where, Live, ModelChoice),
        make: Maker<'_>,
    ) -> io::Result<u8> {
        let how = screen_of(&at);
        self.screen.moves = how.moves;
        if how.full {
            self.screen.go_full(self.term.size().1)?;
        } else if let Some(row) = self.term.cursor_row() {
            self.screen.starts_at(row, self.term.size().1);
        }
        let mut present = Present::new(self.fields(&at, &model), self.screen.theme().measure());
        present.how = how;
        present.wake = self.wake.clone();
        present.kept = crate::efforts::Kept::open_with(
            std::env::home_dir().as_deref(),
            at.settings.as_deref(),
        );
        present.uses_key(self.source.keyed());
        present.records(self.record.clone());
        present.reported = self.reported.clone();
        present.asks_codex(at.codex());
        present.signed_in_as(self.source.address());
        present.draw = self.screen.theme().draw(how.markdown);
        present.local.full = how.full;
        let recall = std::env::var_os("HOME").map_or_else(crate::recall::Recall::off, |home| {
            crate::recall::Recall::open(std::path::Path::new(&home))
        });
        present.reader.set_recall(recall);
        present.local.tell_skills(live.facts.declared.clone());
        let keys = edge::input_with(present.reader_wake.clone(), &self.wake);
        let (width, height) = self.term.size();
        let writer = crate::writer::Writer::spawn(
            io::stdout(),
            self.screen.theme().clone(),
            crate::writer::Init {
                full: how.full,
                moves: how.moves,
                width,
                height,
                cursor_row: self.term.cursor_row(),
            },
            keys.sender(),
            present.reader_wake.origin(),
        )?;
        present.writer = Some(writer);
        loop {
            present.names_of(at.cwd.clone(), &keys);
            present.models.used = model;
            present.cut_at = self.limit;
            present.local.tell_skills(live.facts.declared.clone());
            present.knows(&live.facts.declared, &live.facts.kb);
            present.tasks = live.tasks.clone();
            let folder = crate::sessions::Folder::of(&at.kb, &at.cwd).map_err(io::Error::other)?;
            let earlier = Earlier::new(folder, at.session.clone());
            let played = self.drive(&keys, &mut present, (&live, &at), earlier);
            if matches!(played, Ok(Next::Leave)) && !live.up.load(Ordering::SeqCst) {
                // Leaving does not wait for a slow start, and exits 0 (#921).
                present.finish_writer()?;
                return Ok(0);
            }
            let ended = live.finish();
            let next = match played? {
                Next::Leave => {
                    self.waits = crate::tools::report::waits(&at.kb, &at.cwd);
                    self.last = how.full.then_some(at.session);
                    present.finish_writer()?;
                    let _ = ended?;
                    return Ok(0);
                }
                Next::Open(next) => next,
            };
            ended?;
            self.before = next.run.is_none().then(|| at.session.clone());
            at.session = next.session;
            at.run = next.run.unwrap_or(at.run);
            model = next.model;
            live = Live::spawn(at.clone(), make(model.clone()), self.limit, &self.wake)?;
            if next.confirm {
                send(&live, Event::Mode(Mode::Confirm));
            }
            present = present.next(self.fields(&at, &model), self.screen)?;
        }
    }

    fn fields(&self, at: &Where, model: &ModelChoice) -> Fields {
        let home = std::env::home_dir();
        Fields {
            model: Some(model.id.clone()),
            effort: model.effort.clone(),
            news: News {
                pay: self.source.plan().then_some(Pay::Plan),
                ..News::default()
            },
            place: Place {
                folder: Some(escape(&crate::instructions::shown(
                    &at.cwd,
                    home.as_deref(),
                ))),
                home: home.is_some_and(|home| home == at.cwd),
                branch: crate::start::branch(&at.cwd).as_deref().map(escape),
                ..Place::default()
            },
            ..Fields::default()
        }
    }

    /// What is on the screen before anything happens: the opening, and the
    /// drafts that wait.
    fn first_scene(
        &mut self,
        present: &mut Present,
        (live, at): (&Live, &Where),
        recording: bool,
    ) -> (Scene, Reports, Vec<String>) {
        let mut scene = Scene::default();
        if !recording {
            scene.start_meta.now = at.clock.or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .and_then(|d| i64::try_from(d.as_secs()).ok())
            });
            scene.start_meta.head = crate::start::head(&at.cwd).0;
        }
        let mut notes = Vec::new();
        scene.opened(&self.opening(present, (live, at)));
        let unused = present.kept.unused(&present.models.used.id);
        if let Some(line) = unused.filter(|_| !live.facts.stands.resumed) {
            let line = escape(&line);
            scene.note(&line);
            notes.push(line);
        }
        if let Some(line) = crate::start::KB_LINE.get() {
            let line = escape(line);
            scene.note(&line);
            notes.push(line);
        }
        if let Some(line) = crate::start::PASSED.get() {
            let line = escape(line);
            scene.note(&line);
            notes.push(line);
        }
        if let Some(line) = crate::tools::report::waits(&at.kb, &at.cwd) {
            scene.note(&line);
            notes.push(line);
        }
        let reports = Reports::new(at, live.facts.reports.clone(), &self.wake);
        (scene, reports, notes)
    }

    /// One session's loop.
    fn drive(
        &mut self,
        keys: &edge::Keys,
        present: &mut Present,
        (live, at): (&Live, &Where),
        earlier: Earlier,
    ) -> io::Result<Next> {
        let mut colours = crate::colours::Colours::new(at.cwd.clone(), &self.wake);
        let recording = std::env::var_os("WRITFOLD_RECORD").is_some_and(|v| !v.is_empty());
        let (mut scene, reports, notes) = self.first_scene(present, (live, at), recording);
        let mut recorder = self.start_recorder(present, (live, at), notes);
        let mut workers = Workers {
            signin: SignIn::new(self.source.clone(), &self.wake),
            catalogue: Catalogue::new(self.source.clone(), self.ids.clone(), at),
            earlier,
            reports,
            looks: Looks::new(&self.wake),
            statuses: report::StatusLoader::new(&self.wake),
            first: FirstStart::look(live, at, &self.wake),
        };
        let (started, mut starting) = (present.reader_wake.origin(), Starting::default());
        let clock = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        present.clock.mark(Cause::Input);
        let (mut busy, mut was_ms, mut forgotten) = (false, 0, false);
        loop {
            let came;
            (busy, came) = heard((&mut scene, present), live, busy, &mut recorder);
            if let Some(next) = workers.poll((present, &mut scene, live, busy, came)) {
                return Ok(next);
            }
            present.copied(self.screen)?;
            let size = Size::of(self.term.size());
            workers
                .looks
                .poll((present, &mut scene), self.screen, size)?;
            let now_ms = clock();
            let was_starting = scene.starting;
            starting.poll((present, &mut scene), live, now_ms);
            if scene.starting != was_starting {
                recorder.starting(scene.starting);
            }
            present.take_back(&mut scene);
            workers.first.poll(present, &scene, live);
            let prev_ms = std::mem::replace(&mut was_ms, now_ms);
            present.follow_turn(&mut scene, (prev_ms, now_ms));
            colours.show(&mut present.clock, &mut scene);
            present.slow = forgotten && !keys.waiting();
            self.paint_tick(
                present,
                &scene,
                live,
                (prev_ms, now_ms),
                size,
                &mut recorder,
            )?;
            let due = [
                present.due(now_ms, &scene),
                colours.due().map(|left| after(now_ms, left)),
                starting.due(&scene),
            ];
            let (input, late) = sleep((keys, present), started, (now_ms, &due));
            forgotten = late;
            if input.is_none() {
                recorder.deadline(clock());
            }
            let Some(input) = input.filter(|input| *input != Input::Wake) else {
                continue;
            };
            recorder.input(&input);
            let Some(step) = starting.take(
                present.input(input, self.screen, &scene, size)?,
                (present, &mut scene),
            ) else {
                continue;
            };
            if let Some(next) = self.dispatch_step(
                step,
                (present, &mut scene, live, at, busy, clock()),
                &mut workers,
            ) {
                return Ok(next);
            }
        }
    }

    fn paint_tick(
        &mut self,
        present: &mut Present,
        scene: &Scene,
        live: &Live,
        (was_ms, now_ms): (u64, u64),
        size: Size,
        recorder: &mut crate::record::Recorder,
    ) -> io::Result<()> {
        if let Some(ev) = present.typing_event(now_ms, scene) {
            send(live, ev);
        }
        if present.paint_counted(now_ms, self.screen, scene, size)? {
            recorder.paint(was_ms, now_ms, size.width, size.height);
        }
        Ok(())
    }
}

/// Leaving does not wait for the turn: it is stopped.
fn leave(live: &Live, scene: &Scene, busy: bool) -> Next {
    if busy {
        stop(live, scene, AgentId::MAIN);
    }
    Next::Leave
}

pub(super) fn send(live: &Live, event: Event) {
    tell(live, Msg::Event(event));
}

fn tell(live: &Live, msg: Msg) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed channel means the receiver has gone, and there is no one left to tell"
    )]
    let _ = live.to.send(msg);
}

#[cfg(test)]
pub(super) use asked::subtree;
