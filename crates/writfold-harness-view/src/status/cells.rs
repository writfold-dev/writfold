//! The status line's arithmetic (#1380): numbers in, cells out. No text
//! and no drawing is here, so that the cells crate of #1397 can take it over.
//!
//! Cells are counted from 0. `W` is the terminal's width; the painter clips
//! every row at `W` so the last column is used (#1799). Every end here is
//! the first cell not used.

/// The narrowest width that is laid out; a narrower terminal gets that
/// layout, cut at its edge.
pub const LEAST: usize = 40;
/// A terminal with fewer rows has a status line of one row.
pub const SHORT: usize = 14;
/// Where the left column starts.
pub const LEFT: usize = 2;
/// The cells between the left column and what follows it.
const GUTTER: usize = 3;
/// The mode's slot.
pub const MODE: usize = 9;
/// The compact uppercase label of a share (`WK`, `CTX`, `5H`).
pub const LABEL: usize = 4;
/// A share's number, right-aligned: `100%`.
pub const NUMBER: usize = 4;
/// The cells before a share's meter.
pub const BEFORE_METER: usize = 2;
/// A share's meter.
pub const METER: usize = 10;
/// The cells between two parts of the place, and between model and effort.
pub const PART: usize = 2;
/// The cells between two keys.
pub const KEY_GAP: usize = 3;
/// The first key's slot where it is `ESC`.
pub const ESC: usize = 12;
/// `clean` / `999Δ`: the room a cut branch leaves for the count.
const COUNT: usize = 5;
/// `clean` / `99Δ`.
const FEW: usize = 5;

/// Which rows and columns there are: a function of the terminal's size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    /// Three columns, the meters and the words of the mode.
    Wide,
    /// No meters.
    Words,
    /// No words of the mode.
    Names,
    /// The mode and the model go under the place.
    Two,
    /// No rows for the shares.
    One,
    /// A short terminal: one row, the mode, the keys and the news.
    Row,
}

/// The height alone says whether the line is one row, the width alone what
/// its three rows hold.
pub fn form(width: usize, height: usize) -> Form {
    if height < SHORT {
        return Form::Row;
    }
    match width {
        117.. => Form::Wide,
        96.. => Form::Words,
        80.. => Form::Names,
        60.. => Form::Two,
        _ => Form::One,
    }
}

/// Where each part starts and ends, for a width.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Columns {
    pub form: Form,
    /// The width laid out: never under [`LEAST`].
    pub width: usize,
    /// Where the middle column starts, where there is one.
    pub middle: Option<usize>,
    /// Where the right column and the place for news start.
    pub right: usize,
}

pub fn columns(width: usize, height: usize) -> Columns {
    let form = form(width, height);
    let width = width.max(LEAST);
    // The place for news is the longer one where the widest form fits, and
    // compact at narrow widths (< 80) so `↓ fleet` survives at 60 columns.
    let wide = matches!(form, Form::Wide | Form::Row) && width >= 117;
    let right = width.saturating_sub(if wide {
        29
    } else if width >= 80 {
        21
    } else {
        18
    });
    let middle = match form {
        Form::Wide => Some(width.saturating_sub(70).min(66)),
        Form::Words => Some(width.saturating_sub(61).min(66)),
        Form::Names => Some(width.saturating_sub(45)),
        Form::Two | Form::One | Form::Row => None,
    };
    Columns {
        form,
        width,
        middle,
        right,
    }
}

impl Columns {
    /// The first cell not used: the terminal's right edge (#1799).
    pub fn edge(self) -> usize {
        self.width
    }

    /// Where the left column of the first two rows ends.
    pub fn left_end(self) -> usize {
        match (self.middle, self.form) {
            (Some(middle), _) => middle.saturating_sub(GUTTER),
            (None, Form::One | Form::Row) => self.edge(),
            (None, _) => self.right.saturating_sub(GUTTER),
        }
    }

    /// Where the keys end.
    pub fn keys_end(self) -> usize {
        self.right.saturating_sub(GUTTER)
    }

    /// Where the mode's name stands: one cell earlier with its fill or
    /// brackets, so that the letters stay where they are.
    pub fn mode_at(self, filled: bool) -> usize {
        let at = self.middle.unwrap_or(LEFT);
        at.saturating_sub(usize::from(filled))
    }

    /// Where the words of the mode start.
    pub fn words_at(self) -> usize {
        self.middle.unwrap_or(LEFT).saturating_add(MODE)
    }

    /// Where the model starts, and where it and its effort end.
    pub fn model(self) -> (usize, usize) {
        match self.middle {
            Some(middle) => {
                let wide = if self.form == Form::Names { 21 } else { 37 };
                (middle, middle.saturating_add(wide))
            }
            None => (LEFT.saturating_add(MODE), self.left_end()),
        }
    }

    /// Whether the right column has rows of its own.
    pub fn shares(self) -> bool {
        !matches!(self.form, Form::One | Form::Row)
    }

    /// Whether the middle column says what the mode asks.
    pub fn words(self) -> bool {
        matches!(self.form, Form::Wide | Form::Words)
    }

    /// The cells of the place for news.
    pub fn news(self) -> usize {
        self.edge().saturating_sub(self.right)
    }
}

/// How low a share is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Fine,
    /// 20% left or less.
    Low,
    /// 5% left or less.
    Last,
}

pub fn level(left: u8) -> Level {
    match left {
        0..=5 => Level::Last,
        6..=20 => Level::Low,
        _ => Level::Fine,
    }
}

/// What is left of `of` after `used`, in whole percents: 100 less the share
/// used, rounded up. It is 0 only when nothing is left, as a cut is due only
/// then. `None` when `of` is 0.
pub fn left(used: u64, of: u64) -> Option<u8> {
    let (used, whole) = (u128::from(used), u128::from(of));
    let filled = used.checked_mul(100)?.checked_add(whole.checked_sub(1)?)?;
    let filled = filled.checked_div(whole)?;
    let left = u8::try_from(100_u128.saturating_sub(filled)).ok()?;
    Some(match used < whole {
        true => left.max(1),
        false => 0,
    })
}

/// The lit cells of a meter: none only of nothing, all only of all.
pub fn lit(left: u8) -> usize {
    match left {
        0 => 0,
        100.. => METER,
        left => {
            let cells = usize::from(left).saturating_add(5).div_euclid(10);
            cells.clamp(1, METER.saturating_sub(1))
        }
    }
}

/// The first of `widths` that fits in `room`.
pub fn first_fit(widths: &[usize], room: usize) -> Option<usize> {
    widths.iter().position(|width| *width <= room)
}

/// A part and the cells before it, where it is there.
fn after(width: usize) -> usize {
    match width {
        0 => 0,
        width => width.saturating_add(PART),
    }
}

/// The cells of a branch of `branch` cells in `room`, beside a count and
/// `+N folders` (0 where there is none): all of them where it fits beside
/// what is there now, else what a count of three digits leaves.
pub fn branch(room: usize, branch: usize, count: usize, folders: usize) -> usize {
    let taken = after(count).saturating_add(after(folders));
    if branch.saturating_add(taken) <= room {
        return branch;
    }
    let kept = after(count.max(COUNT)).saturating_add(after(folders));
    room.saturating_sub(kept).min(branch)
}

/// Whether a folder's whole path of `path` cells stands beside all that
/// follows it: the branch, the count and `+N folders`. Two digits of the
/// count are kept free, so that the path does not change with them.
pub fn whole_path(room: usize, path: usize, branch: usize, count: usize, folders: usize) -> bool {
    let taken = (after(branch))
        .saturating_add(after(count.max(FEW)))
        .saturating_add(after(folders));
    path.saturating_add(taken) <= room
}

/// The room of a folder that shares its row with a branch of `branch`
/// cells: what leaves the branch eight cells beside its count.
pub fn beside_branch(room: usize, branch: usize, folders: usize) -> usize {
    let rest = after(branch.min(8))
        .saturating_add(after(COUNT))
        .saturating_add(after(folders));
    room.saturating_sub(rest)
}

/// The cells of the keys kept, with what parts them.
fn spread(widths: &[usize], keep: &[bool]) -> usize {
    let kept = widths.iter().zip(keep).filter(|(_, keep)| **keep);
    let (cells, count) = kept.fold((0_usize, 0_usize), |(cells, count), (width, _)| {
        (cells.saturating_add(*width), count.saturating_add(1))
    });
    cells.saturating_add(count.saturating_sub(1).saturating_mul(KEY_GAP))
}

/// Which of the keys show in `room`: they leave in the order of `leave`,
/// each whole, until the rest fit. What is not in `leave` never goes.
pub fn keys(widths: &[usize], leave: &[usize], room: usize) -> Vec<bool> {
    let mut keep = vec![true; widths.len()];
    for at in leave {
        if spread(widths, &keep) <= room {
            break;
        }
        if let Some(key) = keep.get_mut(*at) {
            *key = false;
        }
    }
    keep
}
