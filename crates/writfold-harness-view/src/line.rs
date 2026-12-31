//! One laid-out row: its text, the tones of its parts and its background.
//!
//! A row keeps its text whole, so widths, wrapping and diffing work on
//! plain text; the tones are marks at byte offsets into it. The edge's
//! theme decides what a tone looks like on a given terminal.

/// How a part of a row is meant, not how it is coloured.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tone {
    Plain,
    /// Secondary text: tool output, hints, statuses.
    Dim,
    /// Chrome: gutters, rules, square box corners, idle meter cells.
    Faint,
    /// The harness's own voice: `❯`, the text chevron `▸`, focus `▸`, acting `/commands`, `PLAN`.
    Accent,
    Good,
    Bad,
    Warn,
    /// What the harness did itself (`◆`), picked `@paths`, `CONFIRM`.
    Host,
    /// A child agent's name, a call still running.
    Amber,
    /// The first three steps of a day cell, under [`Tone::Amber`]; used for
    /// a day of the `/usage` calendar and nowhere else.
    Heat1,
    Heat2,
    Heat3,
    /// Bold, bright text: a tool's name, the main agent's name.
    Strong,
    /// Inline code in the model's text, where its backticks were.
    Code,
    /// A heading of the third level and deeper: bold and dim.
    Subhead,
    /// `*emphasis*` in the model's text: slanted.
    Slant,
    /// The open tab of a decision box, on its own fill, with its padding.
    TabOpen,
    /// The open tab of a high-blast-radius (`outside` / `publish`) decision box.
    TabDanger,
    /// A tab with no answer yet, and Review; the mode `flow`.
    TabWait,
    /// A tab whose answer is a kept yes, or an answered question.
    TabYes,
    /// A tab whose answer is a kept no.
    TabNo,
    /// The mode without a sandbox, on the warning colour: nothing else has
    /// this fill.
    ModeOpen,
    /// The rest of a coloured row on a diff's fill, and the classes of code
    /// (#1457). Only the colour pass puts them on a row.
    SynText,
    SynComment,
    SynKeyword,
    SynFunction,
    SynVariable,
    SynString,
    SynNumber,
    SynType,
}

/// The background a whole row is painted on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fill {
    None,
    /// The operator's own messages.
    Band,
    /// A diff's added row.
    Added,
    /// A diff's removed row.
    Removed,
    /// The row the operator has focused (the agent picker).
    Focus,
}

/// What stands between a row and the one above it in the text the rows
/// were laid from, for a copy (#953).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Join {
    /// A line end: the row starts a line of its own.
    Break,
    /// The space a wrap by word took.
    Space,
    /// Nothing: the row goes on where the one above was cut.
    Cut,
    /// The layout drew the whole row: it is never part of a copy.
    Added,
}

/// One row of text no wider than the width it was laid out for.
///
/// `tone` paints the text up to the first mark; each mark `(at, tone)`
/// paints from byte `at` on. Marks are in order and on char boundaries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub tone: Tone,
    pub text: String,
    pub marks: Vec<(usize, Tone)>,
    pub fill: Fill,
    /// Bytes at the start that the layout drew (a gutter, a bar, a child's
    /// name, a hanging indent): never selected and never copied.
    pub chrome: usize,
    pub joins: Join,
}

impl Line {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Line {
            tone,
            text: text.into(),
            marks: Vec::new(),
            fill: Fill::None,
            chrome: 0,
            joins: Join::Break,
        }
    }

    /// The row with `chrome` bytes of the layout's own at its start, going
    /// on from the row above as `joins` says.
    #[must_use]
    pub fn laid(mut self, chrome: usize, joins: Join) -> Self {
        (self.chrome, self.joins) = (chrome, joins);
        self
    }

    /// A row made of parts, each in its own tone.
    pub fn parts(parts: &[(Tone, &str)]) -> Self {
        let mut line = Line::new(Tone::Plain, String::new());
        for (tone, text) in parts {
            line.push(*tone, text);
        }
        line
    }

    /// Append `text` in `tone`.
    pub fn push(&mut self, tone: Tone, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.text.is_empty() && self.marks.is_empty() {
            self.tone = tone;
        } else if self.tone_at_end() != tone {
            self.marks.push((self.text.len(), tone));
        }
        self.text.push_str(text);
    }

    #[must_use]
    pub fn filled(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    fn tone_at_end(&self) -> Tone {
        self.marks.last().map_or(self.tone, |(_, tone)| *tone)
    }

    /// The row's parts in order, as (tone, text).
    pub fn runs(&self) -> impl Iterator<Item = (Tone, &str)> {
        let starts = std::iter::once((0, self.tone)).chain(self.marks.iter().copied());
        let ends = (self.marks.iter().map(|(at, _)| *at)).chain(std::iter::once(self.text.len()));
        starts
            .zip(ends)
            .filter_map(|((from, tone), to)| self.text.get(from..to).map(|text| (tone, text)))
            .filter(|(_, text)| !text.is_empty())
    }

    /// Keep the first `len` bytes (a char boundary) and the marks in them.
    pub fn truncate(&mut self, len: usize) {
        if len >= self.text.len() {
            return;
        }
        self.text.truncate(len);
        self.marks.retain(|(at, _)| *at < len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_come_back_as_runs() {
        let line = Line::parts(&[
            (Tone::Good, "● "),
            (Tone::Strong, "Read"),
            (Tone::Plain, "(a)"),
        ]);
        assert_eq!(line.text, "● Read(a)");
        let runs: Vec<_> = line.runs().collect();
        assert_eq!(
            runs,
            [
                (Tone::Good, "● "),
                (Tone::Strong, "Read"),
                (Tone::Plain, "(a)")
            ]
        );
    }

    #[test]
    fn a_part_in_the_same_tone_adds_no_mark() {
        let line = Line::parts(&[(Tone::Dim, "a"), (Tone::Dim, "b"), (Tone::Plain, "")]);
        assert!(line.marks.is_empty());
        assert_eq!(line.tone, Tone::Dim);
    }

    #[test]
    fn truncating_drops_the_marks_past_the_cut() {
        let mut line = Line::parts(&[(Tone::Good, "ab"), (Tone::Bad, "cd")]);
        line.truncate(2);
        assert_eq!(line.runs().collect::<Vec<_>>(), [(Tone::Good, "ab")]);
    }
}
