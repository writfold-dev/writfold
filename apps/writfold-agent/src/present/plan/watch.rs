//! The plan of the session's run as the loop keeps it: read off this
//! thread when a turn or a call ends, when the names in the run's `plan/`
//! folder change and on `r`, never on a clock alone. The status row and
//! the screen draw the same read.
use crate::{
    folder_told,
    tools::Kb,
    wake::{Bell, channel},
};
use std::{
    os::fd::OwnedFd,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
use writfold_harness_view::status::Stepped;
use writfold_kb::plan::view::{self, PlanView, facts};

/// How soon a read that found the index busy is tried again.
const AGAIN: Duration = Duration::from_secs(1);

/// Where the plan is read from.
#[derive(Clone, Debug)]
pub(super) struct Source {
    pub(super) kb: PathBuf,
    cwd: PathBuf,
    session: String,
    counted: Arc<view::Counted>,
}

/// Two that read from the same place, whatever each has counted.
impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        (&self.kb, &self.cwd, &self.session) == (&other.kb, &other.cwd, &other.session)
    }
}

impl Source {
    pub(super) fn of(kb: &Kb) -> Self {
        Source {
            kb: kb.kb.clone(),
            cwd: kb.cwd.clone(),
            session: kb.session.clone(),
            counted: Arc::default(),
        }
    }

    /// A screen opened: the files the index is behind are counted again.
    pub(super) fn opened(&mut self) {
        self.counted = Arc::default();
    }

    fn read(&self, judge: bool) -> Result<PlanView, String> {
        let from = view::From {
            kb: Some(&self.kb),
            cwd: &self.cwd,
            session: Some(&self.session),
            run: None,
            now: i64::try_from(crate::auth::now()).unwrap_or(i64::MAX),
            counted: Some(&self.counted),
        };
        view::read(&from, judge).map_err(|error| error.to_string())
    }

    /// Read off this thread; `first` sends the fold before the judgment.
    fn ask(&self, first: bool, wake: &Bell) -> Receiver<Result<PlanView, String>> {
        let (send, receive) = channel(wake);
        let source = self.clone();
        writfold_runtime::threads::spawn(move || {
            // A loop that has gone hears nothing.
            if first {
                drop(send.send(source.read(false)));
            }
            drop(send.send(source.read(true)));
        });
        receive
    }
}

/// `14:02:07` as the operator's clock reads it.
fn clock(zone: i64) -> String {
    let now = i64::try_from(crate::auth::now()).unwrap_or(0);
    let day = now.saturating_add(zone).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, (day / 60) % 60, day % 60)
}

/// The name of the current step, and how the step before it was left, once
/// the current step has moved on.
fn moved(before: &PlanView, after: &PlanView) -> Option<String> {
    let current = |view: &PlanView| match &view.shape {
        facts::Shape::Plan(plan) => plan.place().map(|(at, _)| at.saturating_sub(1)),
        _ => None,
    };
    let (was, is) = (current(before)?, current(after)?);
    let facts::Shape::Plan(plan) = &after.shape else {
        return None;
    };
    let (left, next) = (plan.steps.get(was)?, plan.steps.get(is)?);
    let how = match &left.how {
        facts::How::Done { .. } => "closed",
        facts::How::Skipped { .. } => "skipped",
        _ => return None,
    };
    Some(format!("{} {how}, {} is next", left.name, next.name))
}

type StopHandle = (OwnedFd, Option<writfold_runtime::threads::JoinGuard>);

pub(in super::super) struct Watch {
    pub(super) source: Source,
    pub(super) view: Option<PlanView>,
    /// Why nothing could be read.
    pub(super) failed: Option<String>,
    /// When the gates shown were judged.
    pub(super) judged: Option<String>,
    /// The step that just closed, and when.
    pub(super) news: Option<String>,
    pub(super) zone: i64,
    heard: Option<Receiver<Result<PlanView, String>>>,
    /// Something moved while a read was under way.
    again: bool,
    seen: u64,
    /// The run whose `plan/` folder a thread follows, the pipe whose end
    /// ends that thread, and what it says of a change.
    listed: Option<(String, Option<StopHandle>, Receiver<()>)>,
    wake: Bell,
    /// When the last read found the index busy.
    busy: Option<Instant>,
}

impl Watch {
    pub(super) fn new(source: Source, wake: &Bell) -> Self {
        Watch {
            heard: Some(source.ask(true, wake)),
            wake: wake.clone(),
            source,
            view: None,
            failed: None,
            judged: None,
            news: None,
            zone: crate::usage::day::zone(crate::auth::now()),
            again: false,
            seen: 0,
            listed: None,
            busy: None,
        }
    }

    /// The KB root and working directory for goal checks (#1603, #1652).
    pub(crate) fn kb_and_cwd(&self) -> (&std::path::Path, &std::path::Path) {
        (&self.source.kb, &self.source.cwd)
    }

    /// Something the plan may depend on moved: read again.
    pub(super) fn touch(&mut self) {
        match self.heard {
            Some(_) => self.again = true,
            None => self.heard = Some(self.source.ask(false, &self.wake)),
        }
    }

    fn take(&mut self, read: Result<PlanView, String>) {
        match read {
            Ok(view) => {
                self.busy = (view.index == facts::Index::Unread).then(Instant::now);
                // An index that is busy takes no standing off the screen.
                if view.index == facts::Index::Unread
                    && let Some(kept) = self.view.as_mut()
                {
                    kept.index = facts::Index::Unread;
                    return;
                }
                if matches!(&view.shape, facts::Shape::Plan(plan) if plan.judged) {
                    self.judged = Some(clock(self.zone));
                    if let Some(said) = self.view.as_ref().and_then(|v| moved(v, &view)) {
                        let at = clock(self.zone);
                        self.news = Some(format!("{said} · {}", at.get(..5).unwrap_or_default()));
                    }
                }
                (self.view, self.failed) = (Some(view), None);
            }
            Err(why) => self.failed = Some(why),
        }
    }

    /// Have the `plan/` folder of the run in sight followed: what another
    /// process's event changes. Without a run nothing is.
    fn list(&mut self) {
        let run = self.view.as_ref().map_or("", |view| view.run.as_str());
        if self.listed.as_ref().map_or("", |(of, _, _)| of) == run {
            return;
        }
        self.listed = (!run.is_empty()).then(|| {
            let folder = self.source.kb.join("runs").join(run).join("plan");
            let (post, moved) = channel(&self.wake);
            // With no pipe or no thread the plan is still read at each
            // turn's and call's end.
            let stop = rustix::pipe::pipe().ok().map(|(stopped, stop)| {
                let guard = folder_told::follow(&folder, stopped, post)
                    .map(writfold_runtime::threads::JoinGuard::new);
                (stop, guard)
            });
            (run.to_owned(), stop, moved)
        });
    }

    /// How long until a read that found the index busy is tried again.
    pub(in super::super) fn due(&self) -> Option<Duration> {
        let since = self.busy.filter(|_| self.heard.is_none())?;
        Some(AGAIN.saturating_sub(since.elapsed()))
    }

    /// Take what a read has sent and start the next where one is owed:
    /// whether anything came. `settled` counts the turns and calls that
    /// ended.
    pub(super) fn follow(&mut self, settled: u64) -> bool {
        if std::mem::replace(&mut self.seen, settled) != settled {
            self.touch();
        }
        self.list();
        let moved = |(_, _, moved): &(_, _, Receiver<()>)| moved.try_iter().count();
        if self.listed.as_ref().map_or(0, moved) > 0 {
            self.touch();
        }
        if (self.busy).is_some_and(|since| since.elapsed() >= AGAIN) && self.heard.is_none() {
            self.busy = None;
            self.touch();
        }
        let mut came = false;
        while let Some(from) = &self.heard {
            match from.try_recv() {
                Ok(read) => self.take(read),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.heard = None;
                    if std::mem::take(&mut self.again) {
                        self.touch();
                    }
                }
            }
            came = true;
        }
        came
    }

    /// The plan's row over the status line, or the active followed-flow
    /// pipeline when no plan is open (#1883).
    pub(in super::super) fn stepped(&self) -> Option<Stepped> {
        if let Some(view) = self.view.as_ref()
            && let facts::Shape::Plan(plan) = &view.shape
        {
            let template = plan.templates.join(", ");
            let Some((at, of)) = plan.place() else {
                let place = plan.word.replace('-', " ");
                return (!place.is_empty()).then_some(Stepped {
                    template,
                    place,
                    owes: String::new(),
                });
            };
            let step = plan.steps.get(at.saturating_sub(1))?;
            let owed = step.gates.iter().filter(|g| !g.met).count();
            let owes = match (plan.judged, owed) {
                (false, _) | (_, 0) => String::new(),
                (true, 1) => "owes 1 gate".into(),
                (true, many) => format!("owes {many} gates"),
            };
            return Some(Stepped {
                template,
                place: format!("step {at} of {of} · {}", step.name),
                owes,
            });
        }
        let ws = writfold_kb::workspace::discover(Some(&self.source.kb), &self.source.cwd).ok()?;
        let line =
            writfold_kb::guard::followed::status_line(&ws, &self.source.cwd, &self.source.session);
        if line == "flow: none" {
            return None;
        }
        let (template, place) = match line.split_once("  ") {
            Some((head, rest)) => (head.to_owned(), rest.to_owned()),
            None => (line, String::new()),
        };
        Some(Stepped {
            template,
            place,
            owes: String::new(),
        })
    }
}
