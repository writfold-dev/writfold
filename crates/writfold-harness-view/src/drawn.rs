//! A model's or a program's words as they may be drawn (#1315): what a
//! terminal would act on is shown as text, by the function the box uses. A
//! line end and a tab keep their meaning, and a carriage return at the end
//! of a line is dropped. The model and the journal keep the bytes; only
//! what is drawn goes through here.
use crate::decide::escape;
use writfold_harness::site::Parts;

/// `text` with every control character and direction override shown as
/// text. A line end keeps its meaning, and a tab is four spaces, as a
/// terminal's own tab stops would not be where the layout counted them.
pub(crate) fn drawn(text: &str) -> String {
    let line = |line: &str| {
        let parts: Vec<String> = (line.trim_end_matches('\r').split('\t'))
            .map(escape)
            .collect();
        parts.join("    ")
    };
    let lines: Vec<String> = text.split('\n').map(line).collect();
    lines.join("\n")
}

/// A command as a head holds it: its line breaks kept, what a terminal
/// would act on shown as text.
pub(crate) fn command(subject: &str) -> String {
    drawn(subject.trim_end_matches('\n'))
}

/// A refusal's parts, as they may be drawn.
pub(crate) fn drawn_parts(mut parts: Parts) -> Parts {
    for part in [&mut parts.rule, &mut parts.file, &mut parts.owes] {
        *part = part.as_deref().map(drawn);
    }
    parts
}

/// Byte ranges of `text`, where they stand in `drawn(text)`.
pub(crate) fn moved(text: &str, places: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let whole = drawn(text).len();
    // What is drawn after a byte says where that byte is drawn.
    let at = |byte: usize| Some(whole.saturating_sub(drawn(text.get(byte..)?).len()));
    (places.iter())
        .filter_map(|&(from, to)| Some((at(from)?, at(to)?)))
        .collect()
}

#[cfg(test)]
mod tests;
