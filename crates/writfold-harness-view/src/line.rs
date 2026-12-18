//! One laid-out row.

/// How a row is meant, not how it is coloured: the edge's theme decides.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tone {
    Plain,
    Dim,
    Accent,
    Good,
    Bad,
    Warn,
}

/// One row of text no wider than the width it was laid out for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub tone: Tone,
    pub text: String,
}

impl Line {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Line {
            tone,
            text: text.into(),
        }
    }
}
