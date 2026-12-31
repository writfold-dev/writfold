//! Pre-session interactive screens for starting in the wrong folder (#952):
//! 1. Refusal + project picker / path completion when started in `$HOME`, an
//!    ancestor of `$HOME`, or `/` (`docs/design/start.md#starthome`).
//! 2. Question box when the KB's open run belongs to another local checkout
//!    (`docs/design/start.md#startrun`, in [`other`]).
mod other;
#[cfg(test)]
pub use other::find_other_checkout_run;
pub(super) use other::leave_for_other_checkout;

use crate::{
    start::{
        self,
        projects::{self, ListedProject},
    },
    terminal::Terminal,
    theme::Theme,
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_harness_view::{
    cells::{Draw, Room},
    line::Line,
    scene::wrong::{WrongKind, WrongScreen},
};

/// Outcome of the wrong-folder start screen.
pub enum WrongOutcome {
    /// Operator selected or typed an allowed folder to start in.
    Chosen(PathBuf),
    /// Operator pressed Esc / Ctrl+C; contains the `next:` line to print on stderr.
    Left(String),
}

/// Classify why `cwd` was refused relative to `home`.
pub fn classify(cwd: &Path, home: &Path) -> WrongKind {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    if real(cwd) == real(home) {
        WrongKind::Home
    } else if real(cwd) == Path::new("/") {
        WrongKind::Root
    } else {
        WrongKind::HoldsHome
    }
}

/// Pure key/state machine for the wrong-folder screen (unit-testable without a TTY).
pub struct WrongState {
    pub screen: WrongScreen,
    pub all_projects: Vec<ListedProject>,
    pub visible: Vec<ListedProject>,
    home: PathBuf,
}

impl WrongState {
    pub fn new(
        cwd: &Path,
        home: &Path,
        version: &str,
        all_projects: Vec<ListedProject>,
        load_err: Option<String>,
    ) -> Self {
        let kind = classify(cwd, home);
        let place_label = match kind {
            WrongKind::Home => "~".to_owned(),
            WrongKind::Root => "/".to_owned(),
            WrongKind::HoldsHome => cwd.display().to_string(),
        };
        let first_ok = all_projects
            .iter()
            .find(|p| p.row.off_reason.is_none())
            .map(|p| p.row.folder.clone());
        let next_cmd = match first_ok {
            Some(folder) => format!(
                "choose a project below, or leave and start inside one: cd {folder} && writfold"
            ),
            None => {
                "type the folder of a project, or leave and start inside one: cd FOLDER && writfold"
                    .to_owned()
            }
        };
        let path_mode = all_projects.is_empty();
        let mut state = WrongState {
            screen: WrongScreen {
                version: version.to_owned(),
                kind: Some(kind),
                here: cwd.display().to_string(),
                next_cmd,
                input: String::new(),
                rows: Vec::new(),
                more: 0,
                focus: 0,
                path_mode,
                note: load_err,
                place_label,
            },
            all_projects,
            visible: Vec::new(),
            home: home.to_path_buf(),
        };
        state.refresh();
        state
    }

    pub fn refresh(&mut self) {
        let input = self.screen.input.trim();
        self.screen.path_mode = self.all_projects.is_empty() || projects::looks_like_path(input);
        self.visible = if self.screen.path_mode {
            if input.is_empty() {
                Vec::new()
            } else {
                projects::complete_path(input, &self.home)
            }
        } else {
            let needle = input.to_ascii_lowercase();
            self.all_projects
                .iter()
                .filter(|p| {
                    needle.is_empty()
                        || p.row.folder.to_ascii_lowercase().contains(&needle)
                        || p.row
                            .branch
                            .as_deref()
                            .is_some_and(|b| b.to_ascii_lowercase().contains(&needle))
                })
                .cloned()
                .collect()
        };
        self.screen.rows = self.visible.iter().map(|p| p.row.clone()).collect();
        self.screen.focus = self
            .visible
            .iter()
            .position(|p| p.row.off_reason.is_none())
            .unwrap_or(0);
    }

    fn move_focus(&mut self, down: bool) {
        let selectable: Vec<usize> = self
            .visible
            .iter()
            .enumerate()
            .filter(|(_, p)| p.row.off_reason.is_none())
            .map(|(i, _)| i)
            .collect();
        if selectable.is_empty() {
            return;
        }
        let pos = selectable
            .iter()
            .position(|&i| i == self.screen.focus)
            .unwrap_or(0);
        let next = if down {
            (pos + 1).min(selectable.len().saturating_sub(1))
        } else {
            pos.saturating_sub(1)
        };
        self.screen.focus = selectable[next];
    }

    /// Process one key event; returns `Some(WrongOutcome)` when done.
    pub fn on_key(&mut self, code: KeyCode, mods: KeyModifiers) -> Option<WrongOutcome> {
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        if code == KeyCode::Esc || (ctrl && matches!(code, KeyCode::Char('c' | 'd'))) {
            return Some(WrongOutcome::Left(format!(
                "next: {}",
                self.screen.next_cmd
            )));
        }
        match code {
            KeyCode::Up => self.move_focus(false),
            KeyCode::Down => self.move_focus(true),
            KeyCode::Backspace => {
                self.screen.input.pop();
                self.screen.note = None;
                self.refresh();
            }
            KeyCode::Tab if self.screen.path_mode => {
                if let Some(sel) = self
                    .visible
                    .get(self.screen.focus)
                    .filter(|p| p.row.off_reason.is_none())
                {
                    self.screen.input = sel.row.folder.clone();
                    self.screen.note = None;
                    self.refresh();
                }
            }
            KeyCode::Enter => {
                return self.try_enter();
            }
            KeyCode::Char(c) if !ctrl && !mods.contains(KeyModifiers::ALT) => {
                self.screen.input.push(c);
                self.screen.note = None;
                self.refresh();
            }
            _ => {}
        }
        None
    }

    fn try_enter(&mut self) -> Option<WrongOutcome> {
        let candidate = if let Some(sel) = self
            .visible
            .get(self.screen.focus)
            .filter(|p| p.row.off_reason.is_none())
        {
            sel.path.clone()
        } else {
            let typed = self.screen.input.trim();
            if typed.is_empty() {
                self.screen.note = Some("choose a project or type a folder path".to_owned());
                return None;
            }
            projects::expand_input(typed, &self.home)
        };
        if let Err(why) = start::tree(&candidate, &self.home) {
            let first = why.lines().next().unwrap_or(&why).to_owned();
            self.screen.note = Some(first);
            return None;
        }
        if !candidate.is_dir() {
            self.screen.note = Some(format!("{}: not a folder", candidate.display()));
            return None;
        }
        Some(WrongOutcome::Chosen(candidate))
    }
}

/// Run the interactive wrong-folder screen on the terminal (#952).
pub fn run_wrong_screen(cwd: &Path, home: &Path, version: &str) -> io::Result<WrongOutcome> {
    let state_dir = projects::state_dir_here(home);
    let (entries, load_err) = match projects::load(&state_dir) {
        Ok(list) => (list, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let listed = projects::describe(&entries, home, start::branch, |_| None);
    let mut state = WrongState::new(cwd, home, version, listed, load_err);
    let term = Terminal::enter()?;
    let theme = Theme::detect();
    let outcome = loop {
        let (width, height) = term.size();
        let room = Room {
            draw: if theme.ascii { Draw::Marks } else { Draw::Full },
            width: width.max(20),
            measure: theme.measure(),
        };
        let lines = writfold_harness_view::scene::wrong::paint(&state.screen, room, height.max(12));
        paint_lines(&theme, &lines)?;
        if event::poll(Duration::from_millis(200))?
            && let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
            && let Some(done) = state.on_key(key.code, key.modifiers)
        {
            break done;
        }
    };
    term.leave();
    Ok(outcome)
}

pub(super) fn paint_lines(theme: &Theme, lines: &[Line]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    write!(out, "\x1b[2J\x1b[H")?;
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            write!(out, "\r\n")?;
        }
        for (tone, text) in line.runs() {
            let (open, close) = theme.run(tone, line.fill);
            write!(out, "{open}{}{close}", theme.text(text))?;
        }
    }
    out.flush()
}

/// Check `cwd` against the home/root refusal rule (#936, #952); on an
/// interactive terminal, offer the project list and chdir on selection.
pub(super) fn check_or_pick(
    cwd: PathBuf,
    home: &Path,
    interactive_tty: bool,
) -> io::Result<Result<PathBuf, u8>> {
    let Err(why) = start::tree(&cwd, home) else {
        return Ok(Ok(cwd));
    };
    if !interactive_tty {
        crate::last_word::say(format_args!("writfold: {why}"));
        return Ok(Err(2));
    }
    match run_wrong_screen(&cwd, home, crate::VERSION)? {
        WrongOutcome::Chosen(chosen) => {
            std::env::set_current_dir(&chosen)?;
            Ok(Ok(chosen))
        }
        WrongOutcome::Left(next_line) => {
            crate::last_word::say(next_line);
            Ok(Err(2))
        }
    }
}

/// Remember `cwd` in `$XDG_STATE_HOME/writfold/projects` when enabled (#952).
pub(super) fn remember(cwd: &Path, home: &Path, enabled: bool) {
    if !enabled {
        return;
    }
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    let state_dir = projects::state_dir_here(home);
    let _ = projects::record(&state_dir, cwd, home, now_unix, true);
}

#[cfg(test)]
mod tests;
