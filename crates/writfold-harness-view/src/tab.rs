//! A tab in code a reader may copy (#1325). It is drawn as four spaces, and
//! a row holds it as four noncharacters, one for each cell, so layout counts
//! what the terminal shows and a selection can tell it from four spaces.
//! Whatever paints a row or copies one goes through here.
use std::borrow::Cow;

/// The four cells of one tab, in order.
pub(crate) const CELLS: &str = "\u{fdd0}\u{fdd1}\u{fdd2}\u{fdd3}";

/// Whether `letter` is a cell of a tab.
pub fn cell(letter: char) -> bool {
    CELLS.contains(letter)
}

/// A row's text as it is painted.
pub fn shown(text: &str) -> Cow<'_, str> {
    let safe = crate::inert::net(text);
    if safe.contains(cell) {
        Cow::Owned(safe.replace(cell, " "))
    } else {
        safe
    }
}

/// Copied text: a tab whose four cells are all in it is a tab again, and a
/// part of one is spaces.
pub fn restored(text: &str) -> String {
    text.replace(CELLS, "\t").replace(cell, " ")
}
