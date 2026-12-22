//! Efforts, and what a model may be asked for (#974): the part of
//! [`super`] that is about one model's efforts alone.

/// An effort a provider knows by name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effort {
    /// The provider's `none`.
    Off,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

/// What one model may be asked for. `unset` is a request that states no
/// effort, so the provider's default applies: a list that caps a model's
/// efforts leaves it out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Efforts {
    pub unset: bool,
    pub off: bool,
    pub minimal: bool,
    pub low: bool,
    pub medium: bool,
    pub high: bool,
    pub xhigh: bool,
    pub max: bool,
}

/// An effort as somebody stated it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stated {
    /// No effort: the provider's default.
    Unset,
    Word(Effort),
    /// A word that is none of [`Effort`]'s.
    Other,
}

/// The effort a child's requests state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sent {
    /// The session's, whatever it is.
    Session,
    /// None.
    Unset,
    Word(Effort),
}

/// What both allow.
pub fn both(a: Efforts, b: Efforts) -> Efforts {
    Efforts {
        unset: a.unset && b.unset,
        off: a.off && b.off,
        minimal: a.minimal && b.minimal,
        low: a.low && b.low,
        medium: a.medium && b.medium,
        high: a.high && b.high,
        xhigh: a.xhigh && b.xhigh,
        max: a.max && b.max,
    }
}

/// Whether `set` allows what was stated.
pub fn takes(set: Efforts, stated: Stated) -> bool {
    match stated {
        Stated::Unset => set.unset,
        Stated::Word(Effort::Off) => set.off,
        Stated::Word(Effort::Minimal) => set.minimal,
        Stated::Word(Effort::Low) => set.low,
        Stated::Word(Effort::Medium) => set.medium,
        Stated::Word(Effort::High) => set.high,
        Stated::Word(Effort::Xhigh) => set.xhigh,
        Stated::Word(Effort::Max) => set.max,
        Stated::Other => false,
    }
}

/// Whether `set` allows anything at all.
pub fn open(set: Efforts) -> bool {
    set.unset || set.off || set.minimal || set.low || set.medium || set.high || set.xhigh || set.max
}

/// The least effort `set` names, or none stated when it names no word.
pub fn least(set: Efforts) -> Sent {
    if set.off {
        Sent::Word(Effort::Off)
    } else if set.minimal {
        Sent::Word(Effort::Minimal)
    } else if set.low {
        Sent::Word(Effort::Low)
    } else if set.medium {
        Sent::Word(Effort::Medium)
    } else if set.high {
        Sent::Word(Effort::High)
    } else if set.xhigh {
        Sent::Word(Effort::Xhigh)
    } else if set.max {
        Sent::Word(Effort::Max)
    } else {
        Sent::Unset
    }
}
