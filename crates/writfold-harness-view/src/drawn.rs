//! A model's or a program's words as they may be drawn (#1315): what a
//! terminal would act on is shown as text, by the function the box uses. A
//! line end and a tab keep their meaning, and a carriage return at the end
//! of a line is dropped. The model and the journal keep the bytes; only
//! what is drawn goes through here.
use crate::{
    inert::{self, Rule},
    tab::CELLS,
};
use writfold_harness::site::Parts;

/// `text` with every control character and direction override shown as
/// text. A line end keeps its meaning, and a tab is four spaces, as a
/// terminal's own tab stops would not be where the layout counted them.
pub(crate) fn drawn(text: &str) -> String {
    lined(text, "    ", Rule::Passing)
}

/// [`drawn`] for why something is asked or refused, and for a command:
/// whatever draws as nothing is named too.
pub(crate) fn whole(text: &str) -> String {
    lined(text, "    ", Rule::Whole)
}

fn lined(text: &str, tab: &str, rule: Rule) -> String {
    let lines: Vec<String> = text.split('\n').map(|line| one(line, tab, rule)).collect();
    lines.join("\n")
}

/// [`drawn`] for a program's output, whose tabs a copy gives back.
pub(crate) fn output(text: &str) -> String {
    lined(text, CELLS, Rule::Passing)
}

/// [`output`] for an edit's rows: what the edit adds is shown whole, so
/// that what draws as nothing is seen in the file's new text.
pub(crate) fn edit(text: &str) -> String {
    let rows: Vec<String> = (text.split('\n'))
        .map(|row| {
            let rule = if numbered(row).is_some_and(|(_, sign, _)| sign == '+') {
                Rule::Whole
            } else {
                Rule::Passing
            };
            one(row, CELLS, rule)
        })
        .collect();
    rows.join("\n")
}

/// An edit's output row `92 - text`: its number, sign and text.
pub(crate) fn numbered(row: &str) -> Option<(&str, char, &str)> {
    let (number, rest) = row.split_once(' ')?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (sign, text) = (rest.get(..1)?, rest.get(2..).unwrap_or_default());
    let sign = sign.chars().next().filter(|s| matches!(s, '-' | '+'))?;
    (rest.get(1..2) == Some(" ")).then_some((number, sign, text))
}

/// [`drawn`] for a reply: in a fenced block a copy gives the tabs back.
pub(crate) fn reply(text: &str) -> String {
    let mut fenced = false;
    let lines: Vec<String> = (text.split('\n'))
        .map(|line| {
            let mark = line.trim_start();
            let fence = mark.starts_with("```") || mark.starts_with("~~~");
            let inside = fenced && !fence;
            fenced ^= fence;
            one(line, if inside { CELLS } else { "    " }, Rule::Passing)
        })
        .collect();
    lines.join("\n")
}

/// A prompt as its rows hold it, in the editor and after it is sent: its
/// tabs are cells a copy gives back.
pub fn prompt(text: &str, places: &[usize]) -> inert::Shown {
    inert::shown(text, CELLS, places)
}

/// One line, its tabs as `tab`. A tab's cell that the text itself holds is
/// shown as text, so a copy makes nothing of it.
fn one(line: &str, tab: &str, rule: Rule) -> String {
    // A tab's cell that the text holds is named, as any other.
    let parts: Vec<String> = (line.trim_end_matches('\r').split('\t'))
        .map(|part| inert::written(rule, part))
        .collect();
    parts.join(tab)
}

/// A command as a head holds it: its line breaks kept, what a terminal
/// would act on shown as text.
pub(crate) fn command(subject: &str) -> String {
    whole(subject.trim_end_matches('\n'))
}

/// A refusal's parts, as they may be drawn.
pub(crate) fn drawn_parts(mut parts: Parts) -> Parts {
    for part in [&mut parts.rule, &mut parts.file, &mut parts.owes] {
        *part = part.as_deref().map(whole);
    }
    parts
}

#[cfg(test)]
mod tests;
