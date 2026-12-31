//! `/model` in one screen (#1375): the list of models, and under it the
//! slider of the model in focus, of one height whatever that model takes.
use super::{Form, form, lines, rows, start, used_word, without};
use crate::cells::Room;
use crate::{
    line::{Line, Tone},
    list::{self, Row},
    models::{self, Models},
};

/// Whether `typed` is at the list of models, and not at one model's effort.
pub fn listed(typed: &str) -> bool {
    let rest = typed.trim_start().strip_prefix(models::WORD);
    rest.is_some_and(|rest| !rest.contains(' '))
}

/// The slider's rows for the model the list row `line` names: none for a
/// model without a slider (or an unsigned provider `/login` row).
pub fn levels(models: &Models, line: &str) -> Vec<Row> {
    let Some(id) = line.strip_prefix(models::WORD).map(str::trim_end) else {
        return Vec::new();
    };
    if !models.groups.is_empty() {
        let Some(model) = models.all.iter().find(|m| {
            m.id == id || (!m.provider.is_empty() && format!("{}/{}", m.provider, m.id) == id)
        }) else {
            return Vec::new();
        };
        let words = model.efforts.words();
        if words.is_empty() {
            return Vec::new();
        }
        let in_use = (models.used.id == id || models.used.id == model.id)
            .then_some(models.used.effort.as_deref())
            .flatten();
        let starts = models
            .starts
            .get(id)
            .or_else(|| models.starts.get(&model.id))
            .map(String::as_str);
        return words
            .iter()
            .map(|word| {
                let right = if in_use == Some(*word) {
                    super::IN_USE
                } else if in_use.is_none() && starts == Some(*word) {
                    super::STARTS
                } else {
                    ""
                };
                Row {
                    id: format!("{}{id} {word}", models::WORD),
                    label: (*word).to_owned(),
                    right: right.to_owned(),
                    ..Row::default()
                }
            })
            .collect();
    }
    let head = format!("{} ", line.trim_end());
    rows(models, &head).map_or_else(Vec::new, |(_, rows)| rows)
}

/// The rows the list takes of the terminal with `count` models: its header,
/// the rows shown, the count of the others, the line under it and the empty
/// row before the slider.
fn taken(count: usize) -> usize {
    let shown = count.min(list::SHOWN);
    let more = usize::from(count > shown);
    shown.saturating_add(more).saturating_add(3)
}

/// The form every model's slider takes under this list: by all models and
/// the terminal, so neither the focus nor a filter changes it.
fn shape(models: &Models, room: Room, height: usize) -> Form {
    let most = models.all.iter().map(|model| model.efforts.words().len());
    let above = super::TRACK_CHROME.saturating_add(taken(models.all.len()));
    let free = height.saturating_sub(above);
    form(most.max().unwrap_or(0), super::columns(room), free)
}

/// The slider under the list for the model the row `line` names, `at` its
/// cursor. A model without one has its sentence, and empty rows to the
/// height the others have.
pub fn under(
    models: &Models,
    line: &str,
    at: Option<usize>,
    room: Room,
    height: usize,
) -> Vec<Line> {
    let id = line.strip_prefix(models::WORD).unwrap_or(line).trim_end();
    let Some(model) = models.all.iter().find(|model| model.id == id) else {
        return Vec::new();
    };
    let form = shape(models, room, height);
    let mut out = lines(
        model,
        (
            Some(&models.used),
            models.own.get(&model.id).map(|own| own.word.as_str()),
        ),
        at,
        "",
        form,
        room,
    );
    let tall = match form {
        Form::Track => 8,
        Form::Words => 3,
    };
    out.resize(tall, Line::new(Tone::Plain, ""));
    out
}

/// The rows of the slider a short terminal keeps, `kept` of its words form:
/// the stops with the cursor in brackets first, then the row under them,
/// then the title. A model without a slider has its sentence, and empty rows
/// to the same height.
pub(crate) fn short_under(
    models: &Models,
    line: &str,
    at: Option<usize>,
    room: Room,
    kept: usize,
) -> Vec<Line> {
    // No rows are free here, so the form is the words.
    let all = under(models, line, at, room, 0);
    let id = line.strip_prefix(models::WORD).unwrap_or(line).trim_end();
    let sentence = models.all.iter().find(|model| model.id == id);
    let order: [usize; 3] = match sentence.and_then(|model| without(model, room)) {
        Some(_) => [0, 1, 2],
        None => [1, 2, 0],
    };
    let mut taken: Vec<usize> = order.into_iter().take(kept).collect();
    taken.sort_unstable();
    taken
        .into_iter()
        .filter_map(|at| all.get(at).cloned())
        .collect()
}

/// Where the cursor of `levels` stands before a key has moved it: on the
/// level in use, and on `default` for a model that is not in use.
pub(crate) fn opened(levels: &[Row]) -> Option<usize> {
    start(levels, used_word(levels), "")
}

#[cfg(test)]
mod tests;
