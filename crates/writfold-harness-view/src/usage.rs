//! `/usage` as a screen of its own (#961): the tab row and its faint rule,
//! the body of the chosen tab, and the key line. The first two rows and the
//! last stay; the rows between them scroll.
//!
//! Every number is one a provider reported or one the harness counted from
//! those. What is not known is left blank and said.
//!
//! [`Reading`] is the screen's whole state: which tab, and the first row of
//! its body. Its reducer returns nothing, so no key pressed on the screen
//! can reach the engine.
use crate::cells::{Room, cells, fit_line};
use crate::{
    line::{Line, Tone},
    scene::Scene,
    status::{self, Copying, Held, Hint, Pressed},
};

pub mod asked;
mod date;
mod days;
mod limits;
mod models;
mod overview;
mod past;
mod session;
#[cfg(test)]
mod tests;
mod windows;

pub use limits::ProviderLeft;
pub use models::provider_totals;
pub use past::{ByModel, Cells, Day, Past, Record};
pub use windows::{Mood, Standing, standing};

/// Cells left free at the left of a row, and at the right of a heading.
const MARGIN: usize = 2;
/// The rows that do not scroll: the tab row, its rule and the key line.
const CHROME: usize = 3;
/// From this width a meter has its full cells and a table all its columns.
const WIDE: usize = 80;

/// A tab of the screen. A tab with nothing to show is not listed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tab {
    Overview,
    Session,
    Models,
}

impl Tab {
    /// The tabs listed, first to last; the screen opens on the first.
    pub const ALL: [Tab; 3] = [Tab::Overview, Tab::Session, Tab::Models];

    fn name(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Session => "Session",
            Tab::Models => "Models",
        }
    }
}

/// A key that moves on the screen. Leaving is the host's: it is not here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    /// The tab before: `←`, Shift+Tab.
    Left,
    /// The tab after: `→`, Tab.
    Right,
    /// A tab by its number, from 1.
    Number(u8),
    Up,
    Down,
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// Where the operator is on the screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reading {
    tab: usize,
    top: usize,
}

impl Reading {
    pub fn tab(&self) -> Tab {
        Tab::ALL.get(self.tab).copied().unwrap_or(Tab::Overview)
    }

    /// Follow a key over a body of `rows` rows with `page` of them shown.
    pub fn key(&mut self, key: Key, rows: usize, page: usize) {
        let tabs = Tab::ALL.len();
        let last = rows.saturating_sub(page);
        let top = self.top.min(last);
        let step = page.saturating_sub(1).max(1);
        let to = match key {
            Key::Left => Some(self.tab.saturating_add(tabs.saturating_sub(1))),
            Key::Right => Some(self.tab.saturating_add(1)),
            Key::Number(number) => usize::from(number).checked_sub(1).filter(|at| *at < tabs),
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Top | Key::Bottom => None,
        };
        if let Some(to) = to.and_then(|at| at.checked_rem(tabs)) {
            if to != self.tab {
                (self.tab, self.top) = (to, 0);
            }
            return;
        }
        self.top = match key {
            Key::Up => top.saturating_sub(1),
            Key::Down => top.saturating_add(1).min(last),
            Key::PageUp => top.saturating_sub(step),
            Key::PageDown => top.saturating_add(step).min(last),
            Key::Top => 0,
            Key::Bottom => last,
            Key::Left | Key::Right | Key::Number(_) => top,
        };
    }

    /// The first row shown and the end of the rows shown, of a body of
    /// `rows` rows with `page` of them on screen.
    pub fn window(&self, rows: usize, page: usize) -> (usize, usize) {
        let top = self.top.min(rows.saturating_sub(page));
        (top, top.saturating_add(page).min(rows))
    }
}

/// How the session is signed in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SignIn {
    /// With a ChatGPT plan, and the page where the provider shows and limits
    /// what an app uses of it.
    Plan { page: String },
    /// With an API key.
    Key,
}

/// The words the provider asks an app to show while it uses the operator's plan.
const PLAN: &str = "Using ChatGPT plan";

/// What asking Codex came to so far (#1115).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FromCodex {
    /// The newest answer that stated numbers, and when: it stays while a
    /// later question fails.
    pub stated: Option<(u64, Box<asked::Asked>)>,
    /// The newest answer, and when it arrived.
    pub answer: Option<(u64, asked::Answer)>,
    /// Whether a question is on its way.
    pub asking: bool,
    /// The account Writfold is signed in to, if it has its address.
    pub own: Option<asked::Account>,
}

/// What the screen needs beyond the scene. The host holds it; a part it
/// does not know is none.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct About {
    /// The session's provider's name, from its row of the host's table: no
    /// screen knows a provider by name (#1119).
    pub provider: &'static str,
    /// The main agent's model.
    pub model: Option<String>,
    pub window: Option<u64>,
    /// Where a cut is due, in tokens; zero never.
    pub cut_at: u64,
    pub sign_in: Option<SignIn>,
    /// On a plan, when Codex is asked: what it said.
    pub codex: Option<FromCodex>,
    /// The last request refused for a limit: the agent, the request's
    /// number and the provider's words.
    pub refused: Option<(String, u64, String)>,
    /// Why the last response was not added to the record of use.
    pub unrecorded: Option<String>,
    /// The record of use, which the Overview and the Models tab draw.
    pub record: Record,
    /// How a day's level is drawn.
    pub cells: Cells,
    /// The time the frame is painted, in seconds since 1970, and the
    /// operator's seconds east of UTC.
    pub now: u64,
    pub zone: i64,
    /// Where the provider shows an API key's limits.
    pub key_page: Option<String>,
    /// Multi-provider "What is left" blocks (#1126): one per signed-in
    /// provider, the session's first. Empty keeps the single-provider path.
    pub providers: Vec<ProviderLeft>,
    /// Today's request counts per provider (`(name, requests)`) when >1
    /// provider has requests today (#1126).
    pub today_providers: Vec<(String, u64)>,
}

/// The rows between the chrome, on a screen of `height` rows.
pub fn page(height: usize) -> usize {
    height.saturating_sub(CHROME).max(1)
}

/// The rows of a tab, all of them.
pub fn body(tab: Tab, scene: &Scene, about: &About, room: Room) -> Vec<Line> {
    let rows = match tab {
        Tab::Overview => overview::rows(scene, about, room),
        Tab::Session => session::rows(scene, about, room),
        Tab::Models => models::rows(&about.record, room),
    };
    rows.into_iter()
        .map(|mut line| {
            // The margin is the screen's, not the text's (#953).
            // Trimmed text is never the longer one.
            let spaces = (line.text.len()).saturating_sub(line.text.trim_start_matches(' ').len());
            line.chrome = line.chrome.max(spaces.min(MARGIN));
            fit_line(line, room)
        })
        .collect()
}

/// The screen: `height` rows, the body scrolled to where `reading` is.
pub fn screen(
    reading: &Reading,
    scene: &Scene,
    about: &About,
    room: Room,
    height: usize,
    copying: Option<&Copying>,
) -> Vec<Line> {
    let body = body(reading.tab(), scene, about, room);
    let page = page(height);
    let (top, end) = reading.window(body.len(), page);
    let mut out = vec![tab_row(reading.tab(), about, room), rule(room)];
    out.extend(body.iter().skip(top).take(page).cloned());
    out.resize(page.saturating_add(2), Line::new(Tone::Plain, ""));
    let scrolled = (body.len() > page).then_some((top.saturating_add(1), end, body.len()));
    let asks =
        reading.tab() == Tab::Overview && (about.codex.is_some() || !about.providers.is_empty());
    out.push(key_line(reading.tab(), (scrolled, asks), copying, room));
    out.truncate(height);
    crate::cells::assert_frame(&out, room, &crate::cells::Declared::default());
    out
}

fn rule(room: Room) -> Line {
    let wide = (room.measure)('─').max(1);
    let count = room.width.checked_div(wide).unwrap_or(0);
    Line::new(Tone::Faint, "─".repeat(count))
}

/// `left`, with the first of `right` that fits set dim at the right edge.
fn ended(mut left: Line, right: &[String], room: Room) -> Line {
    let used = cells(&left.text, room.measure);
    let fits = |text: &&String| {
        let need = cells(text, room.measure).saturating_add(MARGIN.saturating_mul(2));
        used.saturating_add(need) <= room.width
    };
    if let Some(text) = right.iter().find(fits) {
        let taken = used
            .saturating_add(cells(text, room.measure))
            .saturating_add(MARGIN);
        left.push(Tone::Plain, &" ".repeat(room.width.saturating_sub(taken)));
        left.push(Tone::Dim, text);
    }
    left
}

/// `Usage`, the tabs, and at the right the model and the sign-in. A narrow
/// row closes the gaps between the tabs, then drops `Usage`.
fn tab_row(on: Tab, about: &About, room: Room) -> Line {
    let laid = |named: bool, gap: usize| {
        let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
        if named {
            line.push(Tone::Strong, "Usage");
            line.push(Tone::Plain, &" ".repeat(gap.saturating_add(MARGIN)));
        }
        for (at, tab) in Tab::ALL.into_iter().enumerate() {
            if at > 0 {
                line.push(Tone::Plain, &" ".repeat(gap));
            }
            if tab == on {
                line.push(Tone::Accent, "▸ ");
                line.push(Tone::Strong, tab.name());
            } else {
                line.push(Tone::Plain, "  ");
                line.push(Tone::Dim, tab.name());
            }
        }
        line
    };
    let line = [laid(true, 3), laid(true, 1)]
        .into_iter()
        .find(|line| cells(&line.text, room.measure) <= room.width)
        .unwrap_or_else(|| laid(false, 1));
    let model = about.model.as_deref().map(crate::decide::escape);
    let signed = about.sign_in.as_ref().map(|how| match how {
        SignIn::Plan { .. } => PLAN.to_owned(),
        SignIn::Key => format!("{} API key", about.provider),
    });
    let both: Vec<String> = model.clone().into_iter().chain(signed).collect();
    let right: Vec<String> = [Some(both.join(" · ")), model]
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .collect();
    fit_line(ended(line, &right, room), room)
}

/// The keys that act here, of those `/help` names for the screen.
fn acting(scrolls: bool, asks: bool) -> Vec<Hint> {
    let all = status::hints(Held::Usage);
    all.into_iter()
        .filter(|hint| {
            let paging = hint.pressed.contains(&Pressed::Scroll)
                || hint.pressed.contains(&Pressed::Page)
                || hint.pressed.contains(&Pressed::Ends);
            match () {
                () if hint.keys == "r" => asks,
                () if paging => scrolls,
                () => true,
            }
        })
        .collect()
}

/// The last row: the keys, and in the place for news the tab and the rows
/// shown. Where they do not all fit, `g G` goes first and `pgup pgdn` next.
fn key_line(
    tab: Tab,
    (scrolled, asks): (Option<(usize, usize, usize)>, bool),
    copying: Option<&Copying>,
    room: Room,
) -> Line {
    let name = format!("usage · {}", tab.name().to_lowercase());
    let place = match scrolled {
        Some((from, end, total)) => vec![
            format!("{name} · rows {from}–{end} of {total}"),
            format!("rows {from}–{end} of {total}"),
            format!("{from}–{end} of {total}"),
        ],
        None => vec![name],
    };
    let keys = acting(scrolled.is_some(), asks);
    let leave = [Pressed::Ends, Pressed::Page];
    status::screen_row((&keys, &leave), &place, copying, room)
}
