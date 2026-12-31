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
use std::io::{self, Write};
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::{Measure, Room};
use writfold_harness_view::{
    clock::Cause,
    declared::Declared,
    line::{Line, Tone},
    plan::{self, About, Action, Frame, Key, Reading},
    scene::Scene,
    status::Stepped,
    usage::Key as Page,
};

mod watch;
use watch::Source;
pub(super) use watch::Watch;

/// The screen while it is open.
#[derive(Debug, Default)]
pub(super) struct Open {
    reading: Reading,
    /// What was painted last: what the keys act on.
    frame: Frame,
    pane: Pane,
    /// The rows painted last; empty paints every row.
    painted: Vec<String>,
}

impl Open {
    /// Lay the next frame whole.
    pub(super) fn resized(&mut self) {
        self.painted.clear();
    }
}

/// Before the first read, or when there is nothing to draw.
fn waiting(failed: Option<&str>, height: usize, room: Room) -> Vec<Line> {
    let said = failed.unwrap_or("reading the plan…");
    let said = writfold_harness_view::inert::shown(said, " ", &[]).text;
    let mut lines = vec![
        Line::parts(&[(Tone::Plain, "  "), (Tone::Accent, "PLAN")]),
        Line::new(Tone::Plain, ""),
        Line::new(Tone::Dim, format!("  {said}")),
    ];
    lines.resize(height.saturating_sub(1), Line::new(Tone::Plain, ""));
    let esc = writfold_harness_view::status::hints(writfold_harness_view::status::Held::Plan);
    let foot = writfold_harness_view::status::screen_row(
        (esc.get(..1).unwrap_or(&[]), &[]),
        &[],
        None,
        room,
    );
    lines.push(foot);
    lines
}

/// The bytes that turn `painted` into `rows`: every row when the count
/// moved, else the rows that did.
fn changed(painted: &[String], rows: &[String]) -> String {
    let whole = painted.len() != rows.len();
    let mut out = String::new();
    for (at, row) in rows.iter().enumerate() {
        if whole || painted.get(at) != Some(row) {
            out.push_str(&format!("\x1b[{};1H{row}", at.saturating_add(1)));
        }
    }
    match out.is_empty() {
        true => out,
        false => format!("{BEGIN}{HIDE_CURSOR}{out}{END}"),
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
        let source = Source::of(kb);
        if self.watch.as_ref().is_none_or(|w| w.source != source) {
            self.watch = Some(Watch::new(source, &self.wake));
        }
    }

    /// The plan's row over the status line.
    pub(super) fn stepped(&self) -> Option<Stepped> {
        self.watch.as_ref().and_then(Watch::stepped)
    }

    /// The session KB root, when known.
    pub(super) fn kb_root(&self) -> Option<&std::path::Path> {
        self.watch.as_ref().map(|w| w.source.kb.as_path())
    }

    /// `/show-plan` opens the screen and reads again.
    pub(super) fn show_plan<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        let Some(watch) = self.watch.as_mut() else {
            return Ok(());
        };
        watch.news = None;
        watch.source.opened();
        watch.touch();
        self.plan = Some(Open::default());
        self.local.screen = true;
        self.clock.mark(Cause::Input);
        self.out_overlay(screen, true)
    }

    fn close_plan<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        self.plan = None;
        self.local.screen = false;
        self.out_overlay(screen, false)
    }

    /// The pager was closed: back to the plan it was opened from, else to
    /// the transcript.
    pub(super) fn page_closed<W: Write>(&mut self, screen: &mut Inline<W>) -> io::Result<()> {
        let Some(open) = self.plan.as_mut() else {
            return self.out_overlay(screen, false);
        };
        open.resized();
        self.local.screen = true;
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
        let (Some(open), Some(watch)) = (self.plan.as_mut(), self.watch.as_mut()) else {
            return Ok(Step::Continue);
        };
        if key == ScreenKey::Again {
            watch.touch();
            return Ok(Step::Continue);
        }
        let (Some(view), Some(key)) = (&watch.view, pressed(key)) else {
            return Ok(Step::Continue);
        };
        let page = size.height.saturating_sub(6).max(1);
        let action = plan::key(view, &mut open.reading, &open.frame, key, page);
        let shown = match action {
            Action::Stay => None,
            Action::Record(path) => {
                Some(sheet("record", &watch.source.kb.join(&path), path.clone()))
            }
            Action::Template(file) => {
                Some(sheet("template", std::path::Path::new(&file), file.clone()))
            }
        };
        if let Some(shown) = shown {
            self.local.screen = false;
            self.page_on(shown, scene, size);
        }
        Ok(Step::Continue)
    }

    /// A read that has sent something is a reason to paint.
    pub(super) fn hear_plan(&mut self, settled: u64) {
        if self.watch.as_mut().is_some_and(|w| w.follow(settled)) {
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
        let (Some(open), Some(watch)) = (self.plan.as_mut(), self.watch.as_ref()) else {
            return Ok(None);
        };
        let lines = match &watch.view {
            Some(view) => {
                let verdict_line = (scene.goal())
                    .and_then(|g| {
                        let snap = g.plan_snap.as_ref()?;
                        let (kb, cwd) = watch.kb_and_cwd();
                        let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
                        let now = i64::try_from(crate::auth::now()).unwrap_or(i64::MAX);
                        let folded = writfold_kb::plan::goal_check::fold_plan(
                            &ws,
                            cwd,
                            g.run.as_deref(),
                            now,
                        );
                        Some(folded.verdict_sentence(&crate::goal::to_kernel_snap(snap)))
                    })
                    .unwrap_or_default();
                let about = About {
                    goal: (scene.goal()).map(|g| (g.shown().to_owned(), verdict_line)),
                    judged: watch.judged.clone(),
                    working: scene.working(AgentId::MAIN),
                    news: watch.news.clone(),
                    zone: watch.zone,
                };
                open.frame = plan::screen(view, &open.reading, &about, room, size.height);
                open.frame.lines.clone()
            }
            None => waiting(watch.failed.as_deref(), size.height, room),
        };
        open.pane.painted(lines.clone(), (0, size.height), 0);
        let rows: Vec<String> = (lines.iter().enumerate())
            .map(|(at, line)| {
                let mut out = String::new();
                inline::row(&mut out, line, Some(room.width), screen.theme());
                if let Some(cells) = open.pane.cells(at, room.measure) {
                    inline::reverse(
                        &mut out,
                        line,
                        &cells,
                        Some(room.width),
                        (screen.theme(), room.measure),
                    );
                }
                out
            })
            .collect();
        let out = changed(&open.painted, &rows);
        open.painted = rows;
        let len = if out.is_empty() {
            0
        } else {
            self.out_overlay_frame(screen, out)?
        };
        Ok(Some(len))
    }
}

#[cfg(test)]
mod tests {
    use super::changed;

    fn rows(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| (*row).to_owned()).collect()
    }

    /// A read that changes one row repaints that row only (#1655).
    #[test]
    fn an_unchanged_row_is_not_painted_again() {
        let before = rows(&["Plan", "current", "keys"]);
        assert_eq!(changed(&before, &before), "");
        let after = changed(&before, &rows(&["Plan", "done", "keys"]));
        assert!(after.contains("\x1b[2;1Hdone"), "{after:?}");
        assert!(
            !after.contains("Plan") && !after.contains("keys"),
            "{after:?}"
        );
        assert!(changed(&[], &before).contains("\x1b[1;1HPlan"));
    }
}
