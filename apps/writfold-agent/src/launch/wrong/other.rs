//! Question box when the KB's open run belongs to another local checkout (#952).
use super::paint_lines;
use crate::{
    start::{self, projects},
    terminal::Terminal,
    theme::Theme,
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_harness_view::{
    cells::{Draw, Room},
    decide::Key as BoxKey,
    open_box::{OtherRunBox, OtherRunChoice},
};

/// Information about an open run belonging to another local checkout (#952).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OtherRunInfo {
    pub run_id: String,
    pub title: String,
    pub step: Option<String>,
    pub about_path: PathBuf,
    pub about_folder: String,
    pub about_branch: Option<String>,
    pub here_folder: String,
    pub here_branch: Option<String>,
}

/// Check if the KB's shared pointer names an open run bound to a different
/// local checkout on disk (respecting `#1582`: only when `cwd` has no current
/// run of its own and the shared run belongs to another existing work tree).
pub fn find_other_checkout_run(kb: &Path, cwd: &Path, home: &Path) -> Option<OtherRunInfo> {
    let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
    let (found, _) = writfold_kb::workspace::seat::current(&ws, &ws.seat)?;
    if found.level != "shared" || writfold_kb::declared::applies::about(&ws, &ws.seat, &found.id) {
        return None;
    }
    let git_dir = &ws.repo.as_ref()?.git_dir;
    let wt_file = git_dir.join("writfold").join("worktrees").join(&found.id);
    let about_path = PathBuf::from(std::fs::read_to_string(&wt_file).ok()?.trim());
    if !about_path.is_dir() {
        return None;
    }
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canon(&about_path) == canon(cwd) {
        return None;
    }
    let run_dir = writfold_kb::workspace::seat::find_run_dir(&ws.root, &found.id)?;
    let text = std::fs::read_to_string(ws.root.join(run_dir).join("manifest.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    if manifest.get("status").and_then(|v| v.as_str()) == Some("closed") {
        return None;
    }
    let title = manifest
        .get("task")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    Some(OtherRunInfo {
        run_id: found.id,
        title,
        step: None,
        about_folder: projects::shorten(&about_path, home),
        about_branch: start::branch(&about_path),
        about_path,
        here_folder: projects::shorten(cwd, home),
        here_branch: start::branch(cwd),
    })
}

/// Interactive prompt for `OtherRunBox` before starting a new run (#952).
pub fn ask_other_run(info: &OtherRunInfo) -> io::Result<OtherRunChoice> {
    let mut box_ = OtherRunBox::default();
    box_.run_id = info.run_id.clone();
    box_.title = info.title.clone();
    box_.step = info.step.clone();
    box_.about_folder = info.about_folder.clone();
    box_.about_branch = info.about_branch.clone();
    box_.here_folder = info.here_folder.clone();
    box_.here_branch = info.here_branch.clone();
    let term = Terminal::enter()?;
    let theme = Theme::detect();
    let choice = loop {
        let (width, _) = term.size();
        let room = Room {
            draw: if theme.ascii { Draw::Marks } else { Draw::Full },
            width: width.max(40),
            measure: theme.measure(),
        };
        paint_lines(&theme, &box_.paint(room, true).lines)?;
        if event::poll(Duration::from_millis(200))?
            && let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
            && let Some(k) = map_key(key.code, key.modifiers)
            && let Some(done) = box_.key(&k)
        {
            break done;
        }
    };
    term.leave();
    Ok(choice)
}

fn map_key(code: KeyCode, mods: KeyModifiers) -> Option<BoxKey> {
    if mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        return Some(BoxKey::Esc);
    }
    match code {
        KeyCode::Esc => Some(BoxKey::Esc),
        KeyCode::Enter => Some(BoxKey::Enter),
        KeyCode::Up | KeyCode::Char('k') => Some(BoxKey::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(BoxKey::Down),
        KeyCode::Char('1') => Some(BoxKey::Digit(1)),
        KeyCode::Char('2') => Some(BoxKey::Digit(2)),
        _ => None,
    }
}

/// If an interactive start without `--run` finds an open run bound to another
/// local checkout, ask before starting; returns `true` if operator chose Leave.
pub(in crate::launch) fn leave_for_other_checkout(
    interactive_tty: bool,
    explicit_run: bool,
    (root, cwd, home): (&Path, &Path, &Path),
) -> io::Result<bool> {
    if !interactive_tty || explicit_run {
        return Ok(false);
    }
    let Some(other) = find_other_checkout_run(root, cwd, home) else {
        return Ok(false);
    };
    if ask_other_run(&other)? == OtherRunChoice::Leave {
        writeln!(
            io::stdout(),
            "cd {} && writfold",
            other.about_path.display()
        )?;
        return Ok(true);
    }
    Ok(false)
}
