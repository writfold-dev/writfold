//! What a prompt brings with it: the files the operator picked with `@`
//! (#1043).
use super::{Named, Wanted};

/// Told just before the prompt it belongs to, and journaled with it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attach {
    /// The prompt these belong to, byte for byte.
    pub text: String,
    /// One call for each picked path, in the prompt's order, as the host
    /// names them. The driver asks their tools and moves them to `reads`
    /// before anything is journaled or applied.
    pub named: Vec<Named>,
    /// Those calls with their effects: what the engine runs and the journal
    /// keeps.
    pub reads: Vec<Wanted>,
    /// Names typed in full that could not be looked up before the prompt
    /// was sent: they went as text, and the model is told.
    pub unlooked: Vec<String>,
    /// Where the prompt names its picked paths, as byte ranges of `text`,
    /// for the transcript (#1050). Nothing decides by them.
    pub places: Vec<(usize, usize)>,
}

/// The most bytes the files of one prompt bring, all together (#1048).
pub const PROMPT_BYTES: usize = 256 * 1024;

/// What marks the arguments of a `read` the harness makes for a prompt. No
/// line range begins with it.
const WITHIN: &str = "\u{1}within:";

/// The arguments of the harness's own `read` with `left` bytes to fill.
pub fn within(left: usize) -> String {
    format!("{WITHIN}{left}")
}

/// The bytes left, when `args` are those of the harness's own `read`.
pub fn left_of(args: &str) -> Option<usize> {
    args.strip_prefix(WITHIN)?.parse().ok()
}
