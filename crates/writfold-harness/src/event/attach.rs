//! What a prompt brings with it: the files the operator picked with `@`
//! (#1043).
use super::Wanted;

/// Told just before the prompt it belongs to, and journaled with it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attach {
    /// The prompt these belong to, byte for byte.
    pub text: String,
    /// One call for each picked path, in the prompt's order.
    pub reads: Vec<Wanted>,
    /// Names typed in full that could not be looked up before the prompt
    /// was sent: they went as text, and the model is told.
    pub unlooked: Vec<String>,
}
