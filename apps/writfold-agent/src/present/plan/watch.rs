//! The plan of the session's run as the loop keeps it: read off this
//! thread when a turn or a call ends, when the names in the run's `plan/`
//! folder change and on `r`, never on a clock alone. The status row and
//! the screen draw the same read.
use crate::tools::Kb;
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    time::{Duration, Instant},
};
use writfold_harness_view::status::Stepped;
use writfold_kb::plan::view::{self, PlanView, facts};

/// How often the names in the run's `plan/` folder are listed, and how
/// soon a read that found the index busy is tried again.
const LISTED: Duration = Duration::from_secs(1);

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
    fn ask(&self, first: bool) -> Receiver<Result<PlanView, String>> {
        let (send, receive): (Sender<_>, _) = mpsc::channel();
        let source = self.clone();
        std::thread::spawn(move || {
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
    listed: (Instant, Vec<OsString>),
    /// When the last read found the index busy.
    busy: Option<Instant>,
}

impl Watch {
    pub(super) fn new(source: Source) -> Self {
        Watch {
            heard: Some(source.ask(true)),
            source,
            view: None,
            failed: None,
            judged: None,
            news: None,
            zone: crate::usage::day::zone(crate::auth::now()),
            again: false,
            seen: 0,
            listed: (Instant::now(), Vec::new()),
            busy: None,
        }
    }

    /// Something the plan may depend on moved: read again.
    pub(super) fn touch(&mut self) {
        match self.heard {
            Some(_) => self.again = true,
            None => self.heard = Some(self.source.ask(false)),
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

    /// The names in the run's `plan/` folder: what another process's event
    /// changes.
    fn names(&self) -> Vec<OsString> {
        let run = self.view.as_ref().map_or("", |view| view.run.as_str());
        if run.is_empty() {
            return Vec::new();
        }
        let folder = self.source.kb.join("runs").join(run).join("plan");
        let entries = std::fs::read_dir(folder).into_iter().flatten();
        let mut names: Vec<_> = entries.filter_map(|e| Some(e.ok()?.file_name())).collect();
        names.sort();
        names
    }

    /// Take what a read has sent and start the next where one is owed:
    /// whether anything came. `settled` counts the turns and calls that
    /// ended.
    pub(super) fn follow(&mut self, settled: u64) -> bool {
        if std::mem::replace(&mut self.seen, settled) != settled {
            self.touch();
        }
        if self.listed.0.elapsed() >= LISTED {
            let names = self.names();
            let changed = !self.listed.1.is_empty() && names != self.listed.1;
            self.listed = (Instant::now(), names);
            if changed {
                self.touch();
            }
        }
        if (self.busy).is_some_and(|since| since.elapsed() >= LISTED) && self.heard.is_none() {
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

    /// The plan's row over the status line; none without a plan.
    pub(in super::super) fn stepped(&self) -> Option<Stepped> {
        let view = self.view.as_ref()?;
        let facts::Shape::Plan(plan) = &view.shape else {
            return None;
        };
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
        Some(Stepped {
            template,
            place: format!("step {at} of {of} · {}", step.name),
            owes,
        })
    }
}
