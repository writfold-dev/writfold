//! The work tree an agent works in.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tree {
    /// The session's own, which one live agent at a time may write
    /// ([`writfold_core::native::fleet`]).
    Shared,
    /// A tree of its own, numbered by `fleet::fresh`.
    Own(u64),
}
