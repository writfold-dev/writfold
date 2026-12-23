//! What a provider stated about its limits with a response (#880). A part
//! it did not state is absent: nothing here is worked out or guessed.

/// One limit as it was stated.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Window {
    /// The provider's own name: `requests`, `tokens`, `primary`.
    pub name: String,
    /// Its length in seconds.
    pub length: Option<u64>,
    /// The share used, in hundredths of a percent.
    pub used: Option<u32>,
    /// What is left, and of how much.
    pub left: Option<(u64, u64)>,
    pub resets: Option<Resets>,
}

/// When a window starts again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Resets {
    /// A time, in seconds since 1970.
    At(u64),
    /// Seconds after the response arrived, and the provider's own words.
    After(u64, String),
}

/// The windows one response stated, and when it arrived.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stated {
    /// Seconds since 1970.
    pub at: u64,
    pub windows: Vec<Window>,
}
