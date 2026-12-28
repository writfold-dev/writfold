//! Request type for `observe` (`crate::observe`); executed by
//! [`crate::govern::observe`].

/// One observation to record.
#[derive(Clone, Debug, Default)]
pub struct Observe {
    pub source: String,
    pub locator: String,
    pub status: String,
    pub revision: Option<String>,
    /// `<gate>.<item>`.
    pub item: Option<String>,
    pub note: Option<String>,
    pub cite: Option<String>,
    /// What a look that found nothing searched (one citation token).
    pub searched: Option<String>,
    /// The run; `None` takes the current-run pointer.
    pub run: Option<String>,
    /// A file holding the look's bytes, kept in a pinned store.
    pub snapshot: Option<String>,
    /// The store for `snapshot`; the only declared store when absent.
    pub store: Option<String>,
}
