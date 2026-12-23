//! What the status box says of a selection and of its copy (#953). `copied`
//! is said only of a clipboard program that took the text; a terminal does
//! not answer, so what it was asked to take is `sent`.
use super::{Hint, cells_of, with_hints};
use crate::{
    decide,
    layout::{self, Room},
    line::{Line, Tone},
};

/// How much is selected: the text's lines, and its characters without the
/// line ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Picked {
    pub lines: usize,
    pub characters: usize,
}

impl Picked {
    pub fn of(text: &str) -> Self {
        Picked {
            lines: text.split('\n').count(),
            characters: text.chars().filter(|letter| *letter != '\n').count(),
        }
    }

    fn words(self) -> String {
        let characters = super::plural(self.characters, "character", "characters");
        match self.lines {
            0 | 1 => characters,
            lines => format!("{lines} lines, {characters}"),
        }
    }
}

/// A selection being made, or how its copy ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Copying {
    /// The button is held.
    Selecting(Picked),
    /// A clipboard program, by name, took the text.
    Copied(Picked, &'static str),
    /// Only the terminal was asked.
    Sent(Picked),
    /// Why the text is nowhere.
    Failed(String),
}

impl Copying {
    fn word(&self) -> (Tone, String) {
        match self {
            Copying::Selecting(_) => (Tone::Accent, "» selecting".to_owned()),
            Copying::Copied(picked, _) => (Tone::Good, format!("✓ copied {}", picked.words())),
            Copying::Sent(picked) => (
                Tone::Good,
                format!("✓ sent {} to the terminal", picked.words()),
            ),
            Copying::Failed(why) => (Tone::Bad, format!("✗ not copied: {}", decide::escape(why))),
        }
    }

    /// What goes after the word, in parts that are dropped whole.
    fn after(&self) -> Vec<String> {
        match self {
            Copying::Selecting(picked) => vec![
                picked.words(),
                "let go to copy".to_owned(),
                "esc drops it".to_owned(),
            ],
            Copying::Copied(_, with) => vec![format!("with {with}")],
            Copying::Sent(_) => vec!["not there? shift+drag selects in the terminal".to_owned()],
            Copying::Failed(_) => vec!["shift+drag selects in the terminal".to_owned()],
        }
    }
}

/// The row: `lead`, the word, then as many whole parts as fit. `then` is what
/// the row says when nothing is selected (a pager's row count): it comes
/// before the hints, and `with …` gives way to it.
pub fn copy_row(
    copying: &Copying,
    (lead, then): (&str, Option<&str>),
    hints: &[Hint],
    room: Room,
) -> Line {
    let (tone, word) = copying.word();
    let mut line = Line::new(Tone::Faint, lead);
    line.push(tone, &word);
    let mut after = copying.after();
    if let Some(then) = then {
        if matches!(copying, Copying::Copied(..)) {
            after.clear();
        }
        after.push(then.to_owned());
    }
    let mut used = cells_of(&line.text, room);
    for part in after {
        let need = cells_of(&part, room).saturating_add(3);
        if used.saturating_add(need) > room.width {
            break;
        }
        line.push(Tone::Dim, " · ");
        line.push(Tone::Dim, &part);
        used = used.saturating_add(need);
    }
    with_hints(layout::fit_line(line, room), hints, room)
}

#[cfg(test)]
mod tests;
