//! What the loop asks of the session in more than one line: `/settle` and
//! `/model`, and what it has heard back.
use super::*;

/// Apply the views that came in: whether the main agent is at work, and
/// whether any came.
pub(super) fn heard(
    (scene, present): (&mut Scene, &mut Present),
    live: &Live,
    mut busy: bool,
    recorder: &mut crate::record::Recorder,
) -> (bool, bool) {
    let mut came = false;
    let stood = (busy, scene.front().is_some());
    while let Ok(views) = live.views.try_recv() {
        recorder.views(&views);
        for view in &views {
            scene.apply(present.heard_of(view));
        }
        busy = scene.working(AgentId::MAIN);
        present.clock.mark(Cause::Stream);
        came = true;
    }
    // The operator waits for the turn an Enter starts, and for a box.
    let stands = (busy, scene.front().is_some());
    if (stands.0 && !stood.0) || (stands.1 && !stood.1) {
        present.clock.mark(Cause::Input);
    }
    (busy, came)
}

/// `/settle`: asked of the session once nothing runs and no box is open.
pub(super) fn settle(present: &mut Present, (scene, busy): (&Scene, bool), live: &Live) {
    if busy || !scene.asks.is_empty() {
        let why = "a turn is running or a box is open: /settle works once it has ended";
        return present.say(why.to_owned());
    }
    let unsure = scene.unsure().iter();
    let unsure = unsure.map(|one| (one.call, one.head.clone())).collect();
    tell(live, Msg::Settle(unsure));
}

/// `/model ID`: taken for the next request, or why not.
pub(super) fn model(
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

/// An agent and every agent below it, from the rows the scene keeps.
pub(in crate::live) fn subtree(scene: &Scene, root: AgentId) -> Vec<AgentId> {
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

/// Esc or `x`: stop the commands and in-flight request for `agent` and its subtree.
pub(super) fn stop(live: &Live, scene: &Scene, agent: AgentId) {
    let below = subtree(scene, agent);
    live.stops.stop_agents(&below);
    live.cancel.stop(agent, &below);
    send(live, Event::Interrupt { agent });
}

/// Background workers polled each turn of the drive loop (#1069, #1793).
pub(super) struct Workers {
    pub(super) signin: SignIn,
    pub(super) catalogue: Catalogue,
    pub(super) earlier: Earlier,
    pub(super) reports: Reports,
    pub(super) looks: Looks,
    pub(super) statuses: report::StatusLoader,
    pub(super) first: FirstStart,
}

impl Workers {
    pub(super) fn poll(
        &mut self,
        (present, scene, live, busy, came): (&mut Present, &mut Scene, &Live, bool, bool),
    ) -> Option<Next> {
        self.signin.poll(present, live);
        self.catalogue.poll(present);
        self.earlier.poll(present);
        if let Some(next) = self.earlier.poll_resume(present, scene, busy) {
            return Some(Next::Open(next));
        }
        self.statuses.poll(present, scene);
        self.reports.poll(present, live, (busy, came));
        self.reports.hear(present, scene);
        None
    }
}

impl Table<'_> {
    /// Start an optional `WRITFOLD_RECORD` recorder with the session header (#1797).
    pub(super) fn start_recorder(
        &mut self,
        present: &Present,
        (live, at): (&Live, &Where),
        notes: Vec<String>,
    ) -> crate::record::Recorder {
        let mut recorder = crate::record::Recorder::from_env();
        if !recorder.active() {
            return recorder;
        }
        let (width, height) = self.term.size();
        let (depth, ascii, light) = {
            let theme = self.screen.theme();
            let depth = match theme.depth() {
                crate::theme::Depth::None => "none",
                crate::theme::Depth::Ansi16 => "ansi16",
                crate::theme::Depth::Ansi256 => "ansi256",
                crate::theme::Depth::True => "true",
            }
            .to_owned();
            (depth, theme.ascii, theme.is_paper())
        };
        let opening = crate::record::RecOpening::from_opening(&self.opening(present, (live, at)));
        let fields = crate::record::RecFields::from_fields(&self.fields(at, &present.models.used));
        recorder.write(&crate::record::Entry::Header {
            width,
            height,
            full: present.how.full,
            moves: present.how.moves,
            markdown: present.how.markdown,
            mouse: present.how.mouse,
            depth,
            ascii,
            light,
            cursor_row: self.term.cursor_row(),
            keyed: self.source.keyed(),
            cut_at: present.cut_at,
            opening: Box::new(opening),
            fields: Box::new(fields),
            notes,
        });
        recorder
    }

    pub(super) fn dispatch_step(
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
        workers: &mut Workers,
    ) -> Option<Next> {
        match step {
            Step::Continue => {}
            Step::Slash(Command::Logout(provider)) => {
                workers.signin.command(provider.as_deref(), present, live);
            }
            Step::Slash(Command::Status) => {
                workers.statuses.request(
                    scene,
                    (present, &self.source),
                    (at, &live.facts),
                    workers.first.home_command(),
                );
            }
            Step::Slash(Command::Tools) => report::tools(scene, present),
            Step::Slash(Command::New) => match open_next(&Command::New, (present, scene, busy)) {
                Ok(next) => return Some(Next::Open(next)),
                Err(why) => present.say(why),
            },
            Step::Slash(Command::Resume(id)) => {
                if scene.starting {
                    present.say(starting::REFUSED.to_owned());
                } else if busy || !scene.asks.is_empty() {
                    present
                        .say("a turn is running: press esc to stop it, then try again".to_owned());
                } else {
                    workers.earlier.check_resume(id, &self.wake);
                }
            }
            Step::Slash(Command::Diff) => workers.looks.diff(&at.cwd),
            Step::Slash(Command::Kb(line)) => workers.looks.kb(&live.facts.kb, line),
            Step::Slash(Command::Load(id)) => tell(live, Msg::Load(id)),
            Step::Slash(Command::Work(words)) => tell(live, Msg::Work(words)),
            Step::Slash(Command::Settle) => settle(present, (scene, busy), live),
            Step::Login(provider) => workers.signin.open(provider.as_deref(), present),
            Step::Offer(choice) => workers.first.answer(choice, (present, scene), live),
            Step::Answer(replies) => modes::answered(replies, (scene, live), &at.cwd),
            step @ (Step::Slash(Command::Mode(_) | Command::Goal(_))
            | Step::Opened(_)
            | Step::Goal(_)) => modes::step(step, present, (scene, live)),
            step @ (Step::Slash(Command::Report(_)) | Step::Report(_)) => {
                workers
                    .reports
                    .step(step, (present, self.screen), (scene, live, busy));
            }
            Step::Auth(task) => workers.signin.task(task, present, live),
            Step::Quit => return Some(leave(live, scene, busy)),
            Step::Allow { id, on } => workers.catalogue.allow(present, (&id, on), scene, live),
            Step::Slash(Command::Model(choice, force)) => {
                model(choice, force, (present, scene), live);
            }
            step => starting::send_on(step, (present, live, scene), now_ms),
        }
        None
    }
}
