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
use asked::{heard, model, settle, stop};

pub(crate) use events::answer_event;
use events::{act, open_next};

/// What the operator chose when the loop ended.
enum Next {
    Leave,
    /// End this session as leaving does, and open that one: a new one, or an
    /// earlier one on the run it was on.
    Open(Opening),
}

struct Opening {
    session: String,
    run: Option<String>,
    model: ModelChoice,
    /// A mode may add questions, and starting over must not remove them.
    confirm: bool,
}

/// How a model is made for a session's thread.
type Maker<'a> = &'a dyn Fn(ModelChoice) -> Make;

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
    let light = crate::standings::screen(std::env::home_dir().as_deref()).light;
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
        let how = crate::standings::screen(std::env::home_dir().as_deref());
        self.screen.moves = how.moves;
        if how.full {
            self.screen.go_full(self.term.size().1)?;
        } else if let Some(row) = self.term.cursor_row() {
            self.screen.starts_at(row, self.term.size().1);
        }
        let mut present = Present::new(self.fields(&at, &model), self.screen.theme().measure());
        present.how = how;
        present.wake = self.wake.clone();
        present.kept = crate::efforts::Kept::open(std::env::home_dir().as_deref());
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
                // Leaving does not wait for a slow start.
                present.finish_writer()?;
                return Ok(crate::session::code(None));
            }
            let ended = live.finish();
            let next = match played? {
                Next::Leave => {
                    self.waits = crate::tools::report::waits(&at.kb, &at.cwd);
                    self.last = how.full.then_some(at.session);
                    present.finish_writer()?;
                    return Ok(crate::session::code(ended?));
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
    ) -> (Scene, Reports) {
        let mut scene = Scene::default();
        scene.opened(&self.opening(present, (live, at)));
        // A resumed session's effort is its journal's.
        let unused = present.kept.unused(&present.models.used.id);
        if let Some(line) = unused.filter(|_| !live.facts.stands.resumed) {
            scene.note(&escape(&line));
        }
        // A full screen covers what was said before it (#1582).
        if let Some(line) = crate::start::PASSED.get() {
            scene.note(&escape(line));
        }
        if let Some(line) = crate::tools::report::waits(&at.kb, &at.cwd) {
            scene.note(&line);
        }
        let reports = Reports::new(at, live.facts.reports.clone(), &self.wake);
        (scene, reports)
    }

    /// One session's loop.
    fn drive(
        &mut self,
        keys: &edge::Keys,
        present: &mut Present,
        (live, at): (&Live, &Where),
        mut earlier: Earlier,
    ) -> io::Result<Next> {
        let mut signin = SignIn::new(self.source.clone(), &self.wake);
        let mut catalogue = Catalogue::new(self.source.clone(), self.ids.clone(), at);
        let looks = Looks::new(&self.wake);
        let mut colours = crate::colours::Colours::new(at.cwd.clone(), &self.wake);
        let (mut scene, mut reports) = self.first_scene(present, (live, at));
        let mut first = FirstStart::look(live, &self.wake);
        let (started, mut starting) = (present.reader_wake.origin(), Starting::default());
        let clock = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        present.clock.mark(Cause::Input);
        let (mut busy, mut was_ms, mut forgotten) = (false, 0, false);
        loop {
            let came;
            (busy, came) = heard((&mut scene, present), live, busy);
            signin.poll(present, live);
            catalogue.poll(present);
            earlier.poll(present);
            reports.poll(present, live, (busy, came));
            reports.hear(present, &mut scene);
            present.copied(self.screen)?;
            let size = Size::of(self.term.size());
            looks.poll((present, &mut scene), self.screen, size)?;
            let now_ms = clock();
            starting.poll((present, &mut scene), live, now_ms);
            present.take_back(&mut scene);
            first.poll(present, &scene, live);
            present.follow_turn(&mut scene, (std::mem::replace(&mut was_ms, now_ms), now_ms));
            colours.show(&mut present.clock, &mut scene);
            present.slow = forgotten && !keys.waiting();
            self.paint_tick(present, &scene, live, now_ms, size)?;
            let due = [
                present.due(now_ms, &scene),
                colours.due().map(|left| after(now_ms, left)),
                starting.due(&scene),
            ];
            let (input, late) = sleep((keys, present), started, (now_ms, &due));
            forgotten = late;
            let Some(input) = input.filter(|input| *input != Input::Wake) else {
                continue;
            };
            let Some(step) = starting.take(
                present.input(input, self.screen, &scene, size)?,
                (present, &mut scene),
            ) else {
                continue;
            };
            if let Some(next) = self.dispatch_step(
                step,
                (present, &mut scene, live, at, busy, clock()),
                (
                    &mut signin,
                    &mut catalogue,
                    &earlier,
                    &mut reports,
                    &looks,
                    &mut first,
                ),
            ) {
                return Ok(next);
            }
        }
    }

    fn dispatch_step(
        &mut self,
        step: Step,
        (present, scene, live, at, busy, now_ms): (
            &mut Present,
            &mut Scene,
            &Live,
            &Where,
            bool,
            u64,
        ),
        (signin, catalogue, earlier, reports, looks, first): (
            &mut SignIn,
            &mut Catalogue,
            &Earlier,
            &mut Reports,
            &Looks,
            &mut FirstStart,
        ),
    ) -> Option<Next> {
        match step {
            Step::Continue => {}
            Step::Slash(Command::Logout) => signin.command(present, live),
            Step::Slash(Command::Status) => {
                report::status(scene, (present, &self.source), (at, &live.facts));
            }
            Step::Slash(Command::Tools) => report::tools(scene, present),
            Step::Slash(command @ (Command::New | Command::Resume(_))) => {
                match open_next(&command, (present, scene, busy), &earlier.folder) {
                    Ok(next) => return Some(Next::Open(next)),
                    Err(why) => present.say(why),
                }
            }
            Step::Slash(Command::Diff) => looks.diff(&at.cwd),
            Step::Slash(Command::Kb(line)) => looks.kb(&live.facts.kb, line),
            Step::Slash(Command::Load(id)) => tell(live, Msg::Load(id)),
            Step::Slash(Command::Work(words)) => tell(live, Msg::Work(words)),
            Step::Slash(Command::Settle) => settle(present, (scene, busy), live),
            Step::Login => signin.open(present),
            Step::Offer(choice) => first.answer(choice, (present, scene), live),
            Step::Answer(replies) => modes::answered(replies, (scene, live)),
            step @ (Step::Slash(Command::Mode(_) | Command::Goal(_))
            | Step::Opened(_)
            | Step::Goal(_)) => modes::step(step, present, (scene, live)),
            step @ (Step::Slash(Command::Report(_)) | Step::Report(_)) => {
                reports.step(step, (present, self.screen), (scene, live, busy));
            }
            Step::Auth(task) => signin.task(task, present, live),
            Step::Quit => return Some(leave(live, scene, busy)),
            Step::Allow { id, on } => catalogue.allow(present, (&id, on), scene, live),
            Step::Slash(Command::Model(choice, force)) => {
                model(choice, force, (present, scene), live);
            }
            step => starting::send_on(step, (present, live, scene), now_ms),
        }
        None
    }

    fn paint_tick(
        &mut self,
        present: &mut Present,
        scene: &Scene,
        live: &Live,
        now_ms: u64,
        size: Size,
    ) -> io::Result<()> {
        if let Some(ev) = present.typing_event(now_ms, scene) {
            send(live, ev);
        }
        present.paint_counted(now_ms, self.screen, scene, size)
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
