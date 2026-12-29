//! The effort slider (#1375, `docs/design/effort.md`): the one component
//! `/effort` and `/model` draw. Its rows are a list's, `default` first and
//! then the model's words; the cursor is that list's focus. Only the drawing
//! and where the cursor starts are here.
use crate::cells::{Room, fit_line};
use crate::{
    line::{Line, Tone},
    list::Row,
    models::{self, Known, Models},
};
use writfold_harness::event::ModelChoice;

mod draw;
pub use draw::lines;
mod screen;
pub use screen::{levels, listed, under};
pub(crate) use screen::{opened, short_under};

/// The command word and the space the slider follows.
pub const WORD: &str = "/effort ";
/// The row that sends no effort.
pub const DEFAULT: &str = "default";
/// What the right cell of the row in use says.
const IN_USE: &str = "in use";
/// What it says of the level a model that is not in use starts on.
const STARTS: &str = "starts here";

/// The narrowest terminal the track is drawn on.
pub const TRACK_WIDTH: usize = 60;
/// The rows that stay for the transcript above the prompt with the track.
pub const ROWS_FREE: usize = 8;
/// The rows the track takes with what stands around it: the prompt's 3, the
/// status box's 3, the slider's 8 and the empty row under it.
pub const TRACK_CHROME: usize = 15;

/// The track, or one row of words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    Track,
    Words,
}

/// The terminal's columns: `room.width` carries the full terminal width
/// now that the painter clips every row at the edge (#1799).
pub fn columns(room: Room) -> usize {
    room.width
}

/// The form for a model of `levels` words on a terminal of `columns` with
/// `rows_free` rows left above the prompt. The stops of a track are at least
/// 7 cells apart.
pub fn form(levels: usize, columns: usize, rows_free: usize) -> Form {
    let apart = columns.saturating_sub(18);
    let tight = (apart.checked_div(levels.saturating_sub(1))).is_some_and(|step| step < 7);
    match columns >= TRACK_WIDTH && rows_free >= ROWS_FREE && !tight {
        true => Form::Track,
        false => Form::Words,
    }
}

/// The start of a line whose ← → are the slider's, and what follows it:
/// `/effort ` or `/model ID `, then the letters typed.
pub fn letters(typed: &str) -> Option<(&str, &str)> {
    if let Some(rest) = typed.strip_prefix(WORD) {
        return Some((WORD, rest.trim_start()));
    }
    let (_, begun) = typed.strip_prefix(models::WORD)?.split_once(' ')?;
    let head = typed.get(..typed.len().saturating_sub(begun.len()))?;
    Some((head, begun.trim_start()))
}

/// The model whose slider shows for this text, and the letters typed.
pub fn shown<'a, 't>(models: &'a Models, typed: &'t str) -> Option<(&'a Known, &'t str)> {
    let (head, letters) = letters(typed)?;
    let id = match head.strip_prefix(models::WORD) {
        Some(id) => id.trim_end(),
        None => &models.used.id,
    };
    let model = models.all.iter().find(|model| model.id == id)?;
    Some((model, letters))
}

/// The rows after `/effort ` (or `/model ID `) and their header: none where
/// the model has no slider.
pub fn rows(models: &Models, typed: &str) -> Option<(String, Vec<Row>)> {
    let (model, _) = shown(models, typed)?;
    let (head, _) = letters(typed)?;
    let words = model.efforts.words();
    let own = (!words.is_empty()).then_some(DEFAULT);
    let in_use =
        (models.used.id == model.id).then(|| models.used.effort.as_deref().unwrap_or(DEFAULT));
    let starts = (models.starts.get(&model.id)).filter(|_| in_use.is_none());
    let right = |word: &str| match starts {
        _ if in_use == Some(word) => IN_USE,
        Some(start) if start == word => STARTS,
        _ => "",
    };
    let row = |word: &str| Row {
        id: format!("{head}{word}"),
        label: word.to_owned(),
        right: right(word).to_owned(),
        ..Row::default()
    };
    let all = own.into_iter().chain(words.iter().copied()).map(row);
    Some((format!("effort of {}", model.id), all.collect()))
}

/// The word of the row in use, or of the one its model starts on.
pub(crate) fn used_word(rows: &[Row]) -> Option<&str> {
    let marked = |row: &&Row| row.right == IN_USE || row.right == STARTS;
    let row = rows.iter().find(marked)?;
    Some(&row.label)
}

/// The row the cursor starts on, or goes to for what is typed: the level in
/// use (`default` for a model that is not), else the first row whose word
/// begins with the letters, else none.
pub fn start(rows: &[Row], used: Option<&str>, typed: &str) -> Option<usize> {
    if !typed.is_empty() {
        return rows.iter().position(|row| row.label.starts_with(typed));
    }
    let own = used.and_then(|word| rows.iter().position(|row| row.label == word));
    own.or((!rows.is_empty()).then_some(0))
}

/// The sentence for a model without a slider.
fn without(model: &Known, room: Room) -> Option<Line> {
    let id = &model.id;
    let said = match model.efforts {
        models::Efforts::Unknown => {
            format!("  the efforts of {id} are not known · /effort WORD sends one")
        }
        models::Efforts::Takes([]) => format!("  {id} takes no effort"),
        models::Efforts::Takes(_) => return None,
    };
    Some(fit_line(Line::new(Tone::Dim, said), room))
}

/// The last row: what is in use, and what the cursor would send. `mark` is
/// the track's `▼`; the words show the cursor in brackets.
fn last(
    model: &Known,
    (used, own): (Option<&ModelChoice>, Option<&str>),
    (at, typed): (Option<&str>, &str),
    form: Form,
) -> Line {
    let in_use = used
        .filter(|used| used.id == model.id)
        .map(|used| used.effort.as_deref().unwrap_or(DEFAULT));
    let mut line = Line::new(Tone::Plain, "  ");
    match in_use {
        Some(word) => {
            line.push(Tone::Good, "●");
            line.push(Tone::Plain, &format!(" {word}"));
            line.push(Tone::Dim, " in use");
        }
        None => line.push(Tone::Dim, &format!("{} is not in use", model.id)),
    }
    let means = |word| match word {
        DEFAULT => Some(match own {
            Some(level) => format!(": no effort is sent, so {level}"),
            None => ": no effort is sent".to_owned(),
        }),
        "none" => Some(": reasoning is turned off".to_owned()),
        _ => None,
    };
    match at {
        Some(word) if Some(word) == in_use => {
            line.push(Tone::Dim, &means(word).unwrap_or_default());
        }
        Some(word) => {
            line.push(Tone::Faint, " · ");
            match form {
                Form::Track => {
                    line.push(Tone::Accent, "▼");
                    line.push(Tone::Plain, " ");
                    line.push(Tone::Strong, word);
                }
                Form::Words => line.push(Tone::Strong, &format!("[{word}]")),
            }
            let means = means(word).unwrap_or_else(|| " from the next request".to_owned());
            line.push(Tone::Dim, &means);
        }
        None => {
            line.push(Tone::Faint, " · ");
            line.push(Tone::Dim, &format!("no level begins with {typed}"));
        }
    }
    line
}

#[cfg(test)]
mod tests;
