//! What Git last said of the work tree.

/// The work tree against `HEAD` and its upstream, as Git last said.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tree {
    /// Not said yet, or there is nothing to ask.
    Unknown,
    /// Git took too long to count.
    Uncounted,
    Counted {
        changed: u64,
        ahead: u64,
        behind: u64,
    },
}

impl Default for Tree {
    /// Nothing is said yet.
    fn default() -> Self {
        Tree::Unknown
    }
}
