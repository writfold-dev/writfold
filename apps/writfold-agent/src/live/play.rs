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
    edge,
    inline::Inline,
    present::{Present, Size, Step},
    session::Where,
    terminal::Terminal,
    theme::Theme,
};
use starting::Starting;
use std::io::{self, Stdout, Write};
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

mod events;
mod modes;
mod starting;

pub(crate) use events::answer_event;
use events::command_event;

/// How long the loop waits for a key while a turn runs, to draw what the
/// worker sends in between.
const BUSY: Duration = Duration::from_millis(30);
/// And while nothing runs: it wakes for a view or a key, not for a clock.
const QUIET: Duration = Duration::from_millis(120);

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
    let live = Live::spawn(at.clone(), make(model.clone()), limit)?;
    // Asked first: a signal must not find the terminal taken and no watch.
    crate::signals::watch();
    let term = Terminal::enter()?;
    let light = crate::standings::screen(std::env::home_dir().as_deref()).light;
    let theme = Theme::detect().on_paper(light);
    let mut screen = Inline::with_theme(io::stdout(), theme);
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
    };
    let played = table.sessions((at, live, model), make);
    let (last, waits) = (table.last.take(), table.waits.take());
    let finished = screen.finish().map(|_| ());
    term.leave();
    let code = played?;
    finished?;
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
    screen: &'a mut Inline<Stdout>,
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
}

impl Table<'_> {
    fn sessions(
        &mut self,
        (mut at, mut live, mut model): (Where, Live, ModelChoice),
        make: Maker<'_>,
    ) -> io::Result<u8> {
        let how = crate::standings::screen(std::env::home_dir().as_deref());
        if how.full {
            self.screen.go_full(self.term.size().1)?;
        } else if let Some(row) = self.term.cursor_row() {
            self.screen.starts_at(row, self.term.size().1);
        }
        let mut present = Present::new(self.fields(&at, &model), self.screen.theme().measure());
        present.how = how;
        present.kept = crate::efforts::Kept::open(std::env::home_dir().as_deref());
        present.uses_key(self.source.keyed());
        present.records(self.record.clone());
        present.reported = self.reported.clone();
        present.asks_codex(at.codex());
        present.signed_in_as(self.source.address());
        present.draw = self.screen.theme().draw(how.markdown);
        present.shared.set_full(how.full);
        let recall = std::env::var_os("HOME").map_or_else(crate::recall::Recall::off, |home| {
            crate::recall::Recall::open(std::path::Path::new(&home))
        });
        let keys = edge::input_with(present.shared.clone(), recall);
        loop {
            present.names_of(at.cwd.clone(), &keys);
            present.models.used = model;
            present.cut_at = self.limit;
            present.declared = live.facts.declared.clone();
            let folder = crate::sessions::Folder::of(&at.kb, &at.cwd).map_err(io::Error::other)?;
            let earlier = Earlier::new(folder, at.session.clone());
            let played = self.drive(&keys, &mut present, (&live, &at), earlier);
            if matches!(played, Ok(Next::Leave)) && !live.up.load(Ordering::SeqCst) {
                // Leaving does not wait for a slow start.
                return Ok(crate::session::code(None));
            }
            let ended = live.finish();
            let next = match played? {
                Next::Leave => {
                    self.waits = crate::tools::report::waits(&at.kb, &at.cwd);
                    self.last = how.full.then_some(at.session);
                    return Ok(crate::session::code(ended?));
                }
                Next::Open(next) => next,
            };
            ended?;
            self.before = next.run.is_none().then(|| at.session.clone());
            at.session = next.session;
            at.run = next.run.unwrap_or(at.run);
            model = next.model;
            live = Live::spawn(at.clone(), make(model.clone()), self.limit)?;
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
        (scene, Reports::new(at, live.facts.reports.clone()))
    }

    /// One session's loop.
    fn drive(
        &mut self,
        keys: &edge::Keys,
        present: &mut Present,
        (live, at): (&Live, &Where),
        mut earlier: Earlier,
    ) -> io::Result<Next> {
        let mut signin = SignIn::new(self.source.clone());
        let mut catalogue = Catalogue::new(self.source.clone(), self.ids.clone(), at);
        let looks = Looks::new();
        let mut colours = crate::colours::Colours::new(at.cwd.clone());
        let (mut scene, mut reports) = self.first_scene(present, (live, at));
        let mut first = FirstStart::look(live);
        let (started, mut starting) = (Instant::now(), Starting::default());
        present.clock.mark(Cause::Input);
        let (mut busy, mut was_ms) = (false, 0);
        loop {
            while let Ok(views) = live.views.try_recv() {
                for view in &views {
                    scene.apply(present.heard_of(view));
                }
                busy = scene.working(AgentId::MAIN);
                present.clock.mark(Cause::Stream);
            }
            signin.poll(present, live);
            catalogue.poll(present);
            earlier.poll(present);
            reports.poll(present, (live, busy));
            reports.hear(present, &mut scene);
            present.copied(self.screen)?;
            looks.poll(present, &mut scene, self.screen, self.term.size())?;
            let now_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            starting.poll((present, &mut scene), live, now_ms);
            present.take_back(&mut scene);
            first.poll(present, &scene, live);
            present.follow_turn(&mut scene, (std::mem::replace(&mut was_ms, now_ms), now_ms));
            colours.show(&mut present.clock, &mut scene);
            let (width, height) = self.term.size();
            let size = Size { width, height };
            present.paint(now_ms, self.screen, &scene, size)?;
            let wait = if busy { BUSY } else { QUIET };
            let Some(input) = edge::wait(keys, Some(colours.wait(wait))) else {
                continue;
            };
            let step = present.input(input, self.screen, &scene, size)?;
            let Some(step) = starting.take(step, (present, &mut scene)) else {
                continue;
            };
            match step {
                Step::Continue => {}
                Step::Slash(Command::Logout) => signin.command(present, live),
                Step::Slash(Command::Status) => {
                    report::status(&mut scene, (present, &self.source), (at, &live.facts));
                    present.clock.mark(Cause::Input);
                }
                Step::Slash(command @ (Command::New | Command::Resume(_))) => {
                    match open_next(&command, (present, &scene, busy), &earlier.folder) {
                        Ok(next) => return Ok(Next::Open(next)),
                        Err(why) => present.say(why),
                    }
                }
                Step::Slash(Command::Diff) => looks.diff(&at.cwd),
                Step::Slash(Command::Kb(line)) => looks.kb(&live.facts.kb, line),
                Step::Slash(Command::Load(id)) => tell(live, Msg::Load(id)),
                Step::Slash(Command::Work(words)) => tell(live, Msg::Work(words)),
                Step::Slash(Command::Settle) => settle(present, (&scene, busy), live),
                Step::Login => signin.open(present),
                Step::Offer(choice) => first.answer(choice, (present, &mut scene), live),
                Step::Answer(replies) => modes::answered(replies, (&mut scene, live)),
                step @ (Step::Slash(Command::Mode(_) | Command::Goal(_))
                | Step::Opened(_)
                | Step::Goal(_)) => {
                    modes::step(step, present, (&mut scene, live));
                }
                step @ (Step::Slash(Command::Report(_)) | Step::Report(_)) => {
                    reports.step(step, (present, self.screen), (&mut scene, live, busy));
                }
                Step::Auth(task) => signin.task(task, present, live),
                Step::Quit => return Ok(leave(live, &scene, busy)),
                Step::Allow { id, on } => catalogue.allow(present, (&id, on), &scene, live),
                Step::Slash(Command::Model(choice, force)) => {
                    model(choice, force, (present, &mut scene), live);
                }
                step => starting::send_on(step, (present, live, &scene), now_ms),
            }
        }
    }
}

/// `/settle`: asked of the session once nothing runs and no box is open.
fn settle(present: &mut Present, (scene, busy): (&Scene, bool), live: &Live) {
    if busy || !scene.asks.is_empty() {
        let why = "a turn is running or a box is open: /settle works once it has ended";
        return present.say(why.to_owned());
    }
    let unsure = scene.unsure().iter();
    let unsure = unsure.map(|one| (one.call, one.head.clone())).collect();
    tell(live, Msg::Settle(unsure));
}

/// `/model ID`: taken for the next request, or why not.
fn model(
    choice: ModelChoice,
    force: bool,
    (present, scene): (&mut Present, &mut Scene),
    live: &Live,
) {
    match present.refusal(&choice).filter(|_| !force) {
        Some(why) => scene.note(&escape(&why)),
        None => {
            let event = model_event(choice);
            if let Event::Model(sent) = &event {
                scene.kept = present.row_end.take().map(|end| (sent.clone(), end));
            }
            send(live, event);
        }
    }
    present.clock.mark(Cause::Input);
}

/// The session `/new` or `/resume ID` opens, or why not now. It is looked at
/// before this session ends: a session that cannot be opened ends nothing.
fn open_next(
    command: &Command,
    (present, scene, busy): (&Present, &Scene, bool),
    folder: &crate::sessions::Folder,
) -> Result<Opening, String> {
    if scene.starting {
        return Err(starting::REFUSED.to_owned());
    }
    if busy || !scene.asks.is_empty() {
        return Err("a turn is running: press esc to stop it, then try again".to_owned());
    }
    let (session, run) = match command {
        Command::Resume(id) => (id.clone(), Some(folder.check(id)?)),
        _ => (crate::launch::fresh_session(), None),
    };
    // A new session goes on with the model in use; an earlier one's own
    // choice is in its journal.
    let model = scene.model.as_ref().unwrap_or(&present.models.used);
    Ok(Opening {
        confirm: run.is_none() && scene.mode_in_force() == Mode::Confirm,
        session,
        run,
        model: model.clone(),
    })
}

/// Leaving does not wait for the turn: it is stopped.
fn leave(live: &Live, scene: &Scene, busy: bool) -> Next {
    if busy {
        stop(live, scene, AgentId::MAIN);
    }
    Next::Leave
}

/// A step the engine takes.
fn act(step: Step, live: &Live, scene: &Scene) {
    let event = match step {
        Step::Submit(text) => Event::Prompt {
            agent: AgentId::MAIN,
            text,
        },
        Step::TakeBack => Event::TakeBack,
        Step::Mail(to, text) => Event::OperatorMail { to, text },
        Step::Mode(mode) => Event::Mode(mode),
        Step::Rewind(keep) => Event::Rewind {
            agent: AgentId::MAIN,
            keep,
        },
        Step::Slash(command) => match command_event(command) {
            Some(event) => event,
            None => return,
        },
        Step::Stop(agent) => return stop(live, scene, agent),
        Step::Interrupt => return stop(live, scene, AgentId::MAIN),
        // The loop's own.
        Step::Continue
        | Step::Login
        | Step::Auth(_)
        | Step::Allow { .. }
        | Step::Report(_)
        | Step::Offer(_)
        | Step::Opened(_)
        | Step::Goal(_)
        | Step::Answer(_)
        | Step::Quit => return,
    };
    send(live, event);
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

/// An agent and every agent below it, from the rows the scene keeps.
pub(super) fn subtree(scene: &Scene, root: AgentId) -> Vec<AgentId> {
    let mut found = vec![root];
    let mut at = 0;
    while let Some(parent) = found.get(at).copied() {
        let kids: Vec<AgentId> = (scene.agents.iter())
            .filter(|row| row.parent == Some(parent) && !found.contains(&row.agent))
            .map(|row| row.agent)
            .collect();
        found.extend(kids);
        at += 1;
    }
    found
}

/// Esc or `x`: the commands of the agent and its descendants end now, from
/// this thread (the engine's is blocked in the command), and the request
/// in flight ends with them; then the interrupt goes through the engine,
/// which closes the calls as uncertain.
fn stop(live: &Live, scene: &Scene, agent: AgentId) {
    let below = subtree(scene, agent);
    live.stops.stop_agents(&below);
    live.cancel.stop(agent, &below);
    send(live, Event::Interrupt { agent });
}
