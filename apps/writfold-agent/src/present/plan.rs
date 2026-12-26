//! `/show-plan` on the loop's side (#1654): the plan read off this thread
//! through `writfold-kb`, its keys, and painting it on the alternate
//! screen. It reads the stored index as it is and writes nothing; nothing
//! here asks the engine for anything.
use super::{Present, Size, Step};
use crate::{
    cursor::HIDE_CURSOR,
    edge::ScreenKey,
    inline::{self, BEGIN, END, Inline},
    look::Sheet,
    select::{Pane, Picking, Unit},
    tools::Kb,
};
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
};
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{
    clock::Cause,
    declared::Declared,
    line::{Line, Tone},
    plan::{self, About, Action, Frame, Key, Reading},
    scene::Scene,
    usage::Key as Page,
};
use writfold_kb::plan::view::{self, PlanView, facts};

/// Where the plan is read from.
#[derive(Clone, Debug)]
pub(super) struct Source {
    kb: PathBuf,
    cwd: PathBuf,
    session: String,
}

impl Source {
    fn of(kb: &Kb) -> Self {
        Source {
            kb: kb.kb.clone(),
            cwd: kb.cwd.clone(),
            session: kb.session.clone(),
        }
    }

    fn read(&self, judge: bool) -> Result<PlanView, String> {
        let from = view::From {
            kb: Some(&self.kb),
            cwd: &self.cwd,
            session: Some(&self.session),
            run: None,
            now: i64::try_from(crate::auth::now()).unwrap_or(i64::MAX),
        };
        view::read(&from, judge).map_err(|error| error.to_string())
    }

    /// Read off this thread; `first` sends the fold before the judgment.
    fn ask(&self, first: bool) -> Receiver<Result<PlanView, String>> {
        let (send, receive): (Sender<_>, _) = mpsc::channel();
        let source = self.clone();
        std::thread::spawn(move || {
            // A screen closed before the read ends hears nothing.
            if first {
                drop(send.send(source.read(false)));
            }
            drop(send.send(source.read(true)));
        });
        receive
    }
}

/// The screen while it is open.
#[derive(Debug)]
pub(super) struct Open {
    source: Source,
    heard: Option<Receiver<Result<PlanView, String>>>,
    view: Option<PlanView>,
    /// Why nothing could be read.
    failed: Option<String>,
    /// When the gates shown were judged.
    judged: Option<String>,
    reading: Reading,
    /// What was painted last: what the keys act on.
    frame: Frame,
    pane: Pane,
    painted: String,
    zone: i64,
}

impl Open {
    fn new(source: Source) -> Self {
        Open {
            heard: Some(source.ask(true)),
            source,
            view: None,
            failed: None,
            judged: None,
            reading: Reading::default(),
            frame: Frame::default(),
            pane: Pane::default(),
            painted: String::new(),
            zone: crate::usage::day::zone(crate::auth::now()),
        }
    }

    /// Lay the next frame whole.
    pub(super) fn resized(&mut self) {
        self.painted.clear();
    }

    fn clock_now(&self) -> String {
        let now = i64::try_from(crate::auth::now()).unwrap_or(0);
        let day = now.saturating_add(self.zone).rem_euclid(86_400);
        format!("{:02}:{:02}:{:02}", day / 3600, (day / 60) % 60, day % 60)
    }

    fn take(&mut self, read: Result<PlanView, String>) {
        match read {
            Ok(view) => {
                // An index that is busy takes no standing off the screen.
                if view.index == facts::Index::Unread
                    && let Some(kept) = self.view.as_mut()
                {
                    kept.index = facts::Index::Unread;
                    return;
                }
                if matches!(&view.shape, facts::Shape::Plan(plan) if plan.judged) {
                    self.judged = Some(self.clock_now());
                }
                (self.view, self.failed) = (Some(view), None);
            }
            Err(why) => self.failed = Some(why),
        }
    }

    /// Take what a read has sent: whether anything came.
    fn hear(&mut self) -> bool {
        let mut came = false;
        while let Some(from) = &self.heard {
            match from.try_recv() {
                Ok(read) => self.take(read),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.heard = None,
            }
            came = true;
        }
        came
    }

    /// Before the first read, or when there is nothing to draw.
    fn waiting(&self, height: usize) -> Vec<Line> {
        let said = self.failed.as_deref().unwrap_or("reading the plan…");
        let said = writfold_harness_view::inert::shown(said, " ", &[]).text;
        let mut lines = vec![
            Line::parts(&[(Tone::Plain, "  "), (Tone::Strong, "Plan")]),
            Line::new(Tone::Plain, ""),
            Line::new(Tone::Dim, format!("  {said}")),
        ];
        lines.resize(height.saturating_sub(1), Line::new(Tone::Plain, ""));
        lines.push(Line::new(Tone::Dim, "  esc back"));
        lines
    }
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

/// The plan's key for a key of a screen.
fn pressed(key: ScreenKey) -> Option<Key> {
    Some(match key {
        ScreenKey::Move(key) | ScreenKey::Wheel(key) => match key {
            Page::Up => Key::Up,
            Page::Down => Key::Down,
            Page::PageUp => Key::PageUp,
            Page::PageDown => Key::PageDown,
            Page::Top => Key::Top,
            Page::Bottom => Key::Bottom,
            _ => return None,
        },
        ScreenKey::Take => Key::Enter,
        ScreenKey::Current => Key::Current,
        ScreenKey::Close | ScreenKey::Again => return None,
    })
}

/// The file a record's row names, as the pager shows it.
fn sheet(name: &'static str, path: &std::path::Path, title: String) -> Sheet {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|error| format!("could not be read: {error}"));
    let rows = (text.lines())
        .map(|line| writfold_harness_view::inert::shown(line, " ", &[]).text)
        .collect();
    Sheet { name, title, rows }
}

impl Present {
    /// What the session declares and where its plan is read from.
    pub fn knows(&mut self, declared: &Declared, kb: &Kb) {
        self.declared = declared.clone();
        self.source = Some(Source::of(kb));
    }

    /// `/show-plan` opens the screen and starts its read.
    pub(super) fn show_plan<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        let Some(source) = self.source.clone() else {
            return Ok(());
        };
        self.plan = Some(Open::new(source));
        self.shared.set_screen(true);
        self.clock.mark(Cause::Input);
        screen.overlay(true)
    }

    fn close_plan<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        self.plan = None;
        self.shared.set_screen(false);
        screen.overlay(false)
    }

    /// The pager was closed: back to the plan it was opened from, else to
    /// the transcript.
    pub(super) fn page_closed<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        let Some(open) = self.plan.as_mut() else {
            return screen.overlay(false);
        };
        open.resized();
        self.shared.set_screen(true);
        self.clock.mark(Cause::Input);
        Ok(())
    }

    /// A key of the screen.
    pub(super) fn plan_key<W: Write>(
        &mut self,
        key: ScreenKey,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if key == ScreenKey::Close {
            if self.plan.is_some() {
                self.close_plan(screen)?;
            }
            return Ok(Step::Continue);
        }
        self.clock.mark(Cause::Input);
        let Some(open) = self.plan.as_mut() else {
            return Ok(Step::Continue);
        };
        if key == ScreenKey::Again {
            if open.heard.is_none() {
                open.heard = Some(open.source.ask(false));
            }
            return Ok(Step::Continue);
        }
        let (Some(view), Some(key)) = (&open.view, pressed(key)) else {
            return Ok(Step::Continue);
        };
        let page = size.height.saturating_sub(6).max(1);
        let action = plan::key(view, &mut open.reading, &open.frame, key, page);
        let shown = match action {
            Action::Stay => None,
            Action::Record(path) => {
                Some(sheet("record", &open.source.kb.join(&path), path.clone()))
            }
            Action::Template(file) => {
                Some(sheet("template", std::path::Path::new(&file), file.clone()))
            }
        };
        if let Some(shown) = shown {
            self.shared.set_screen(false);
            self.page_on(shown, scene, size);
        }
        Ok(Step::Continue)
    }

    /// A read that has sent something is a reason to paint.
    pub(super) fn hear_plan(&mut self) {
        if self.plan.as_mut().is_some_and(Open::hear) {
            self.clock.mark(Cause::Stream);
        }
    }

    /// Paint the screen if it is open and the pager is not over it: the
    /// bytes written. A request that waits for the operator closes it
    /// first, so that its box is shown.
    pub(super) fn paint_plan<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Option<usize>> {
        if self.plan.is_none() {
            return Ok(None);
        }
        if !scene.asks.is_empty() {
            self.pager = None;
            self.close_plan(screen)?;
            return Ok(None);
        }
        if self.pager.is_some() {
            return Ok(None);
        }
        self.mouse(true, screen)?;
        let room = self.room(size);
        let Some(open) = self.plan.as_mut() else {
            return Ok(None);
        };
        let lines = match &open.view {
            Some(view) => {
                let about = About {
                    goal: (scene.goal()).map(|g| (g.shown().to_owned(), String::new())),
                    judged: open.judged.clone(),
                    working: scene.working(AgentId::MAIN),
                    news: None,
                    zone: open.zone,
                };
                open.frame = plan::screen(view, &open.reading, &about, room, size.height);
                open.frame.lines.clone()
            }
            None => open.waiting(size.height),
        };
        open.pane.painted(lines.clone(), (0, size.height), 0);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}\x1b[H");
        for (at, line) in lines.iter().enumerate() {
            if at > 0 {
                out.push_str("\r\n");
            }
            inline::row(&mut out, line, screen.theme());
            if let Some(cells) = open.pane.cells(at, room.measure) {
                inline::reverse(&mut out, line, &cells, (screen.theme(), room.measure));
            }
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
