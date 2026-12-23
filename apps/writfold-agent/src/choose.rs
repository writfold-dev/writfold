//! `writfold-agent choose` (#1155): one list of checkboxes on `/dev/tty`,
//! and the ticked ids on standard output, for a script that then acts. It
//! does nothing else.
//!
//! Exit 0 when answered (Esc answers with nothing), 130 on Ctrl+C, 2 when
//! it cannot draw, with one line on standard error and nothing drawn.
mod screen;

use crate::{editor, inline, theme::Theme};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use screen::Screen;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use writfold_harness_view::{
    choose::{Chooser, Key, List, MOST_DOES, MOST_ROWS, Row},
    decide::ARM_MS,
    layout::Room,
    markdown::Draw,
};

/// Below this many columns there is no list.
const NARROWEST: u16 = 40;
/// How often a signal is looked for.
const LOOK: Duration = Duration::from_millis(50);
const CANNOT: u8 = 2;

/// One list of checkboxes, drawn on the terminal; the ticked ids are
/// printed, one a line.
#[derive(Parser)]
#[command(name = "writfold-agent choose")]
struct Args {
    /// The word on the list's tab.
    #[arg(long, allow_hyphen_values = true)]
    title: String,
    /// The question.
    #[arg(long, allow_hyphen_values = true)]
    lead: String,
    /// One more row under the question.
    #[arg(long, allow_hyphen_values = true)]
    note: Option<String>,
    /// A row, once for each, in order.
    #[arg(long, required = true, num_args = 3, value_names = ["ID", "LABEL", "SAYS"], allow_hyphen_values = true)]
    row: Vec<String>,
    /// What ticking a row would run, write or fetch; up to three a row.
    #[arg(long, num_args = 3, value_names = ["ID", "LABEL", "TEXT"], allow_hyphen_values = true)]
    does: Vec<String>,
}

/// How the list ended.
enum End {
    Answered(Vec<String>),
    /// By Ctrl+C or a signal: the exit code.
    Stopped(u8),
}

/// `choose` when it is the first word; `None` leaves the line to the rest of
/// the program.
pub fn main_with(args: &[String]) -> Option<u8> {
    let (first, rest) = args.split_first()?;
    if first != "choose" {
        return None;
    }
    let line = std::iter::once("writfold-agent choose").chain(rest.iter().map(String::as_str));
    let parsed = match Args::try_parse_from(line) {
        Ok(parsed) => parsed,
        Err(error) if !error.use_stderr() => {
            return Some(match write!(io::stdout().lock(), "{error}") {
                Ok(()) => 0,
                Err(_) => CANNOT,
            });
        }
        Err(error) => {
            let said = error.to_string();
            let first = said.lines().next().unwrap_or_default();
            return Some(cannot(first.trim_start_matches("error: ")));
        }
    };
    Some(match list(parsed).and_then(ask) {
        Ok(End::Answered(ids)) => print(&ids),
        Ok(End::Stopped(code)) => code,
        Err(why) => cannot(&why),
    })
}

fn cannot(why: &str) -> u8 {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "stderr itself failed; nowhere to report"
    )]
    let _ = writeln!(
        io::stderr().lock(),
        "writfold-agent choose: {}",
        editor::clean(why)
    );
    CANNOT
}

fn print(ids: &[String]) -> u8 {
    let mut out = io::stdout().lock();
    let wrote = ids.iter().try_for_each(|id| writeln!(out, "{id}"));
    match wrote.and_then(|()| out.flush()) {
        Ok(()) => 0,
        Err(error) => cannot(&format!("standard output: {error}")),
    }
}

/// The list the line asks for, or what is wrong with it.
fn list(args: Args) -> Result<List, String> {
    let plain = |text: &String| !text.chars().any(char::is_control);
    let all_plain = plain(&args.title)
        && plain(&args.lead)
        && args.note.iter().all(plain)
        && args.row.iter().all(plain)
        && args.does.iter().all(plain);
    if !all_plain {
        return Err("a text holds a control character".to_owned());
    }
    let mut rows: Vec<Row> = Vec::new();
    for [id, label, says] in args.row.as_chunks::<3>().0 {
        if id.is_empty() || id.contains(char::is_whitespace) {
            return Err(format!("not an id: '{id}'"));
        }
        if rows.iter().any(|row| row.id == *id) {
            return Err(format!("two rows are '{id}'"));
        }
        rows.push(Row {
            id: id.clone(),
            label: label.clone(),
            says: says.clone(),
            does: Vec::new(),
        });
    }
    if rows.len() > MOST_ROWS {
        return Err(format!("more than {MOST_ROWS} rows"));
    }
    for [id, label, text] in args.does.as_chunks::<3>().0 {
        let row = rows.iter_mut().find(|row| row.id == *id);
        let row = row.ok_or_else(|| format!("--does names no row: '{id}'"))?;
        if row.does.len() == MOST_DOES {
            return Err(format!("more than {MOST_DOES} --does for '{id}'"));
        }
        row.does.push((label.clone(), text.clone()));
    }
    Ok(List {
        title: args.title,
        lead: args.lead,
        note: args.note,
        rows,
    })
}

/// The list's rows as this terminal shows them now: each painted, with its
/// cells. `None` when they do not fit on the screen.
fn frame(chooser: &Chooser, theme: &Theme, size: (u16, u16)) -> Option<Vec<(String, usize)>> {
    let (columns, rows) = size;
    let room = Room {
        width: usize::from(columns.max(NARROWEST)).saturating_sub(1),
        measure: theme.measure(),
        draw: Draw::Marks,
    };
    // The cursor rests on a row of its own under the list.
    let most = usize::from(rows).saturating_sub(1);
    let lines = chooser.paint(room, Some(most));
    let painted = |line: &writfold_harness_view::line::Line| {
        let mut out = String::new();
        inline::row(&mut out, line, theme);
        (out, line.text.chars().map(room.measure).sum())
    };
    (lines.len() <= most).then(|| lines.iter().map(painted).collect())
}

/// The signal that came, or 0.
fn signals() -> io::Result<Arc<AtomicUsize>> {
    let came = Arc::new(AtomicUsize::new(0));
    for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
        let number = usize::try_from(signal).unwrap_or(0);
        signal_hook::flag::register_usize(signal, Arc::clone(&came), number)?;
    }
    Ok(came)
}

/// Draw the list and take keys until it is answered. Its rows are removed
/// and the terminal given back before this returns.
fn ask(list: List) -> Result<End, String> {
    if std::env::var_os("TERM").is_some_and(|term| term == "dumb") {
        return Err("TERM is dumb".to_owned());
    }
    let theme = Theme::detect();
    let mut chooser = Chooser::new(list);
    chooser.bare = theme.colourless();
    let size = screen::size().map_err(|error| format!("no terminal: {error}"))?;
    if size.0 < NARROWEST {
        return Err(format!("the terminal is narrower than {NARROWEST} columns"));
    }
    let first = frame(&chooser, &theme, size).ok_or("the terminal has too few rows")?;
    let came = signals().map_err(|error| format!("signals: {error}"))?;
    let mut screen = Screen::open().map_err(|error| format!("no terminal: {error}"))?;
    let ended = converse(&mut screen, &mut chooser, (&theme, size), first, &came);
    let removed = screen.erase(screen::size().map_or(size.0, |now| now.0));
    drop(screen);
    ended
        .and_then(|end| removed.map(|()| end))
        .map_err(|error| format!("the terminal: {error}"))
}

fn converse(
    screen: &mut Screen,
    chooser: &mut Chooser,
    (theme, mut size): (&Theme, (u16, u16)),
    first: Vec<(String, usize)>,
    came: &AtomicUsize,
) -> io::Result<End> {
    screen.paint(&first, size.0)?;
    // No key answers what was not read: what was typed before the list, or
    // as it appeared, is dropped.
    let armed = Instant::now() + Duration::from_millis(ARM_MS);
    loop {
        let signal = came.load(Ordering::SeqCst);
        if signal != 0 {
            let code = u8::try_from(signal.saturating_add(128)).unwrap_or(u8::MAX);
            return Ok(End::Stopped(code));
        }
        // A terminal that hung up is looked for here: crossterm reads its end
        // of file for ever.
        if screen.wait(LOOK)? {
            return Err(io::Error::other("the terminal is gone"));
        }
        if !event::poll(Duration::ZERO)? {
            continue;
        }
        match event::read()? {
            Event::Resize(columns, rows) => size = (columns, rows),
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if interrupts(key) {
                    return Ok(End::Stopped(130));
                }
                let Some(key) = named(key).filter(|_| Instant::now() >= armed) else {
                    continue;
                };
                if let Some(ids) = chooser.press(key) {
                    return Ok(End::Answered(ids));
                }
            }
            Event::Key(_)
            | Event::Paste(_)
            | Event::Mouse(_)
            | Event::FocusGained
            | Event::FocusLost => continue,
        }
        // A screen grown too short keeps the rows it shows.
        if let Some(rows) = frame(chooser, theme, size) {
            screen.paint(&rows, size.0)?;
        }
    }
}

fn interrupts(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
}

/// The list's name for a key, if it has one.
fn named(key: KeyEvent) -> Option<Key> {
    if (key.modifiers).intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
        return None;
    }
    Some(match key.code {
        KeyCode::Up | KeyCode::Char('k') => Key::Up,
        KeyCode::Down | KeyCode::Char('j') => Key::Down,
        KeyCode::Char(' ') => Key::Toggle,
        KeyCode::Char(c @ '1'..='9') => Key::Digit(u8::try_from(c.to_digit(10)?).ok()?),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc | KeyCode::Char('q') => Key::Esc,
        _ => return None,
    })
}
