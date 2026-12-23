//! The count of uncertain calls, as an input of the engine.

/// What became of the count of uncertain calls (#972).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Count {
    /// The session was resumed: what is counted is from an earlier sitting.
    Carried,
    /// The operator ended the count, having looked.
    Dismissed,
}
