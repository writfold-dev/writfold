//! `/mode` as a screen of its own (#1435): the four modes, and for the one in
//! focus what is asked now and who says so. Every verdict here is the
//! engine's ([`ModesShown`]); this words it and lays it out.
use crate::cells::{Room, cells, fit_line};
use crate::{
    line::{Fill, Line, Tone},
    status::{self, Copying, Held, Hint, Pressed},
    usage::Key,
};
use writfold_harness::event::{Mode, ModesShown, Now, Row as MRow, mode_within};

mod rows;
#[cfg(test)]
mod tests;

/// Cells left free at the left of a row and after the last column.
const MARGIN: usize = 2;
/// Under this width the key line says where it is only for hidden rows.
const NARROW: usize = 70;

/// Where the operator is on the screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Choosing {
    focus: usize,
    top: usize,
}

/// What the screen needs beside the engine's answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Here {
    /// The mode in force.
    pub mode: Mode,
    /// The loosest mode this session may be in.
    pub ceiling: Mode,
}

/// The screen as laid out: its rows, and which of them scroll.
#[derive(Debug, Eq, PartialEq)]
pub struct Screen {
    pub rows: Vec<Line>,
    /// The table's rows, all of them.
    pub body: Vec<Line>,
    /// The first row of the screen that scrolls, and how many do.
    pub from: usize,
    pub page: usize,
    /// The first row of the body shown.
    pub top: usize,
}

impl Choosing {
    /// The screen opens on the mode in force.
    pub fn on(mode: Mode) -> Self {
        let focus = order().iter().position(|one| *one == mode);
        Choosing {
            focus: focus.unwrap_or(0),
            top: 0,
        }
    }

    pub fn mode(&self) -> Mode {
        order().get(self.focus).copied().unwrap_or(Mode::Auto)
    }

    /// Follow a key: `↑↓` go over the modes, the others scroll a table of
    /// `rows` rows with `page` of them shown.
    pub fn key(&mut self, key: Key, rows: usize, page: usize) {
        let last = rows.saturating_sub(page);
        let top = self.top.min(last);
        let step = page.saturating_sub(1).max(1);
        let focus = self.focus;
        match key {
            Key::Up => self.focus = focus.saturating_sub(1),
            Key::Down => self.focus = focus.saturating_add(1).min(order().len().saturating_sub(1)),
            Key::PageUp => self.top = top.saturating_sub(step),
            Key::PageDown => self.top = top.saturating_add(step).min(last),
            Key::Top => self.top = 0,
            Key::Bottom => self.top = last,
            Key::Left | Key::Right | Key::Number(_) => {}
        }
    }

    /// The wheel scrolls the table and leaves the focus where it is.
    pub fn wheel(&mut self, key: Key, rows: usize, page: usize) {
        let last = rows.saturating_sub(page);
        let top = self.top.min(last);
        match key {
            Key::Up => self.top = top.saturating_sub(1),
            Key::Down => self.top = top.saturating_add(1).min(last),
            Key::PageUp | Key::PageDown | Key::Top | Key::Bottom => self.key(key, rows, page),
            Key::Left | Key::Right | Key::Number(_) => {}
        }
    }

    /// The mode `enter` switches to; none above the ceiling.
    pub fn taken(&self, here: Here) -> Option<Mode> {
        Some(self.mode()).filter(|mode| mode_within(*mode, here.ceiling))
    }
}

/// The modes as listed, strictest first.
fn order() -> [Mode; 4] {
    [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open]
}

fn name(mode: Mode) -> &'static str {
    crate::scene::mode::word(mode)
}

/// Whether the engine's row for a command in open says it stays inside.
fn kept(shown: &ModesShown) -> bool {
    let mut open = shown.modes.iter().filter(|(mode, _)| *mode == Mode::Open);
    open.any(|(_, rows)| {
        (rows.iter()).any(|says| says.row == MRow::Outside && says.now == Now::Refused)
    })
}

/// What a mode asks, as the list says it.
fn asks(mode: Mode, kept: bool) -> &'static str {
    match mode {
        Mode::Confirm => "asks before every change",
        Mode::Auto => "asks beyond the work tree",
        Mode::Flow => "asks to leave the sandbox",
        Mode::Open if kept => "sandboxed",
        Mode::Open => "no sandbox",
    }
}

/// `line` filled to cell `at`, then `text`.
fn set(line: &mut Line, at: usize, (tone, text): (Tone, &str), room: Room) {
    let gap = at.saturating_sub(cells(&line.text, room.measure));
    line.push(Tone::Plain, &" ".repeat(gap));
    line.push(tone, text);
}

/// One row of the list of modes.
fn listed(mode: Mode, focus: Mode, (here, kept): (Here, bool), room: Room) -> Line {
    let open = mode_within(mode, here.ceiling);
    let mut line = match mode == focus {
        true => Line::new(Tone::Accent, "❯ "),
        false => Line::new(Tone::Plain, "  "),
    };
    line.push(if open { Tone::Strong } else { Tone::Dim }, name(mode));
    let tone = if mode == focus {
        Tone::Plain
    } else {
        Tone::Dim
    };
    set(&mut line, 12, (tone, asks(mode, kept)), room);
    let right = match () {
        () if !open => Some((Tone::Dim, "not here".to_owned())),
        () if mode == here.mode => Some((Tone::Good, "● now".to_owned())),
        () if mode == Mode::Open => Some((Tone::Dim, "/mode open".to_owned())),
        () => None,
    };
    if let Some((tone, text)) = right {
        let end = room.width.saturating_sub(MARGIN);
        let at = end.saturating_sub(cells(&text, room.measure));
        if at > cells(&line.text, room.measure) {
            set(&mut line, at, (tone, &text), room);
        }
    }
    let line = fit_line(line, room);
    match mode == focus {
        true => line.filled(Fill::Focus),
        false => line,
    }
}

/// The list in one row, where the screen is short.
fn across(focus: Mode, here: Here, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, "");
    for mode in order() {
        line.push(Tone::Plain, "  ");
        let mark = match () {
            () if mode == focus => (Tone::Accent, "❯ "),
            () if mode == here.mode => (Tone::Good, "● "),
            () => (Tone::Plain, ""),
        };
        line.push(mark.0, mark.1);
        line.push(
            if mode == focus {
                Tone::Strong
            } else {
                Tone::Dim
            },
            name(mode),
        );
    }
    fit_line(line, room)
}

fn title(room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, "  ");
    line.push(Tone::Strong, "Mode");
    let text = "this session";
    let at = room
        .width
        .saturating_sub(MARGIN.saturating_add(cells(text, room.measure)));
    if at > cells(&line.text, room.measure) {
        set(&mut line, at, (Tone::Dim, text), room);
    }
    line
}

fn rule(room: Room) -> Line {
    let wide = (room.measure)('─').max(1);
    let count = room.width.checked_div(wide).unwrap_or(0);
    Line::new(Tone::Faint, "─".repeat(count))
}

/// The keys that act here, of those `/help` names for the screen.
fn acting(takes: bool, scrolls: bool) -> Vec<Hint> {
    let all = status::hints(Held::Modes);
    all.into_iter()
        .filter(|hint| {
            let enter = hint.pressed.contains(&Pressed::Choose);
            let page = hint.pressed.contains(&Pressed::Page);
            (takes || !enter) && (scrolls || !page)
        })
        .collect()
}

/// The screen: `height` rows. The list of modes, the table's head and the key
/// line stay; the table's rows scroll.
pub fn screen(
    choosing: &Choosing,
    shown: &ModesShown,
    here: Here,
    room: Room,
    height: usize,
    copying: Option<&Copying>,
) -> Screen {
    let focus = choosing.mode();
    let body = rows::table(shown, focus, here, room);
    let full = order().map(|mode| listed(mode, focus, (here, kept(shown)), room));
    let blank = || Line::new(Tone::Plain, "");
    let mut head = vec![title(room), rule(room), blank()];
    head.extend(full);
    head.extend([blank(), rows::header(focus, room)]);
    // Where the whole does not fit, the list takes one row.
    if head.len().saturating_add(body.len()).saturating_add(1) > height {
        head = vec![
            title(room),
            rule(room),
            across(focus, here, room),
            rows::header(focus, room),
        ];
    }
    let page = height.saturating_sub(head.len()).saturating_sub(1).max(1);
    let top = choosing.top.min(body.len().saturating_sub(page));
    let from = head.len();
    let mut out = head;
    out.extend(body.iter().skip(top).take(page).cloned());
    out.resize(from.saturating_add(page), blank());
    let end = top.saturating_add(page).min(body.len());
    let scrolls = body.len() > page;
    // On a narrow screen the keys have the row, unless rows are hidden.
    let chosen = format!("mode · {}", name(focus));
    let rows = format!("{}–{end} of {}", top.saturating_add(1), body.len());
    let place = match (scrolls, room.width < NARROW) {
        (true, false) => vec![format!("{chosen} · rows {rows}"), format!("rows {rows}")],
        (true, true) => vec![rows],
        (false, false) => vec![chosen],
        (false, true) => Vec::new(),
    };
    let keys = acting(choosing.taken(here).is_some(), scrolls);
    let leave = [Pressed::Page];
    out.push(status::screen_row((&keys, &leave), &place, copying, room));
    out.truncate(height);
    crate::cells::assert_frame(&out, room, &crate::cells::Declared::default());
    Screen {
        rows: out,
        body,
        from,
        page,
        top,
    }
}
