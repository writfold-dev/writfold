//! The `/login` screen (#1120): a breadcrumb, a rule, a body of words,
//! links, a masked row and rows to choose, and the key line at the bottom.
//! The host says what stands on it, names included, and which row is in
//! focus; this crate lays it out and says which screen rows choose what.
use crate::{
    layout::{self, Room},
    line::{Fill, Join, Line, Tone},
};

mod items;

/// The cells at the left of every row of the body.
const MARGIN: usize = 2;
/// The rows that do not scroll: the breadcrumb, its rule and the key line.
const CHROME: usize = 3;

/// How a provider stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    SignedIn,
    Environment,
    NotSignedIn,
    /// A sign-in that ran out and could not be renewed.
    Ended,
    /// The provider refused the stored key.
    Refused,
}

/// One provider of the list: two rows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Provider {
    pub name: String,
    pub state: State,
    /// The sign-in: a plan or a key.
    pub kind: String,
    /// The account, the key's last characters or the variable's name.
    pub whose: String,
    /// What the second row says, the least telling last.
    pub detail: Vec<String>,
    /// The tightest window's name and the share of it left, where the
    /// provider stated one.
    pub left: Option<(String, u8)>,
}

/// One thing on the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    Gap,
    /// Words, wrapped at a word.
    Text(Tone, String),
    /// An address: cut at any character, never shortened.
    Link(String),
    /// Text that is typed hidden: what it is, and how many characters.
    Masked {
        label: String,
        typed: usize,
    },
    /// A row to choose, with its number.
    Choice {
        label: String,
        note: String,
    },
    /// A row to choose: a provider of the list.
    Provider(Provider),
    /// The first of a provider's models, and how many it has.
    Models(Vec<String>, usize),
    /// A limit the provider stated: its name, the share left, its reset.
    Window {
        label: String,
        left: u8,
        resets: Option<String>,
    },
}

impl Item {
    /// Whether the focus can rest on it.
    pub fn chooses(&self) -> bool {
        matches!(self, Item::Choice { .. } | Item::Provider(_))
    }
}

/// What the screen shows.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Page {
    /// The steps to here: `Login`, a provider, its way in.
    pub crumbs: Vec<String>,
    pub items: Vec<Item>,
    /// The key line, from the fullest to the shortest: the first that fits.
    pub keys: Vec<String>,
}

impl Page {
    /// How many rows the focus can rest on.
    pub fn choices(&self) -> usize {
        self.items.iter().filter(|item| item.chooses()).count()
    }
}

/// The screen as laid out.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub rows: Vec<Line>,
    /// For each row of `rows`, the choice a press on it makes.
    pub hits: Vec<Option<usize>>,
}

/// `page` on `height` rows, the focus on its choice `focus`.
pub fn screen(page: &Page, focus: usize, room: Room, height: usize) -> Laid {
    let body = items::rows(page, focus, room);
    let avail = height.saturating_sub(CHROME).max(1);
    // Scrolled so that the focused rows show.
    let of_focus = |(_, hit): &(Line, Option<usize>)| *hit == Some(focus);
    let first = body.iter().position(of_focus).unwrap_or(0);
    // An index of a list in memory, plus one: nothing saturates.
    let end = body
        .iter()
        .rposition(of_focus)
        .map_or(0, |at| at.saturating_add(1));
    let top = end.saturating_sub(avail).min(first);

    let mut laid = Laid::default();
    laid.rows.push(crumbs(&page.crumbs, room));
    laid.rows.push(rule(room));
    laid.hits.resize(2, None);
    for (line, hit) in body.into_iter().skip(top).take(avail) {
        laid.rows.push(line);
        laid.hits.push(hit);
    }
    let blank = avail.saturating_add(2).saturating_sub(laid.rows.len());
    for _ in 0..blank {
        laid.rows.push(Line::new(Tone::Plain, ""));
        laid.hits.push(None);
    }
    laid.rows.push(key_line(&page.keys, room));
    laid.hits.push(None);
    laid.rows.truncate(height);
    laid.hits.truncate(height);
    laid.rows = (laid.rows.into_iter())
        .map(|line| layout::fit_line(line, room))
        .collect();
    laid
}

fn cells(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

fn crumbs(crumbs: &[String], room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
    for (at, crumb) in crumbs.iter().enumerate() {
        if at > 0 {
            line.push(Tone::Faint, " › ");
        }
        line.push(Tone::Strong, crumb);
    }
    layout::fit_line(line, room)
}

fn rule(room: Room) -> Line {
    let wide = (room.measure)('─').max(1);
    let count = room.width.checked_div(wide).unwrap_or(0);
    Line::new(Tone::Faint, "─".repeat(count))
}

fn key_line(keys: &[String], room: Room) -> Line {
    let fits = |text: &&String| cells(text, room) <= room.width;
    let text = keys.iter().find(fits).or_else(|| keys.last());
    Line::new(Tone::Dim, text.cloned().unwrap_or_default())
}

/// A row of the body that nothing chooses.
fn plain(line: Line) -> (Line, Option<usize>) {
    (line, None)
}
