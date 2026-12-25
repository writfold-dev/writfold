//! Why a hook has no view of the index (#1441).
//!
//! A hook that gets no view opens the index as it did before, and on a
//! busy KB that can end in "not decided". The reason there was no view
//! was dropped, so nobody could tell a KB that kept changing from an
//! error on the way. It is kept here, and the guard says it beside the
//! reason the index gave.

/// Why there is no view: the caller opens the index as it did before.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Unseen {
    /// None was asked for or none is needed: the reader is not admitted,
    /// the KB is not under Git, there is no index this build reads, or
    /// the index is at the KB.
    Unasked,
    /// Git cannot compare the commit the index was stored at with this
    /// one.
    Uncompared,
    /// The files that differ are more than a view derives.
    Large,
    /// The hook's time ended while it read.
    Late,
    /// The KB or the index changed during each of the hook's reads.
    Moving,
    /// The index was busy in every try the hook had.
    Busy,
    /// Another work tree's index could not be read in the time a hook has
    /// for that (#1357).
    Slow,
    /// An earlier hook here found the same, of the same file, and the wait
    /// after that is not over.
    Tried,
    /// An error on the way, after every try that the hook had.
    Failed(String),
}

impl Unseen {
    /// What a call that was not decided is told beside the reason the
    /// index gave; `None` when there is nothing to add: no view was
    /// asked for, or the index says the same itself (the hook's time
    /// ended, the index is busy).
    pub fn said(&self) -> Option<String> {
        match self {
            Self::Unasked | Self::Late | Self::Busy => None,
            Self::Uncompared => {
                Some("Git cannot compare the commit the index was stored at with this one".into())
            }
            Self::Large => Some(format!("they are more than {}", super::BYTES_SAID)),
            Self::Moving => {
                Some("the KB or its index changed during each of the hook's reads".into())
            }
            Self::Slow => Some(
                "looking through another work tree's index took more than a second; a hook \
                 tries it again in a few seconds"
                    .into(),
            ),
            Self::Tried => Some(
                "looking through another work tree's index took more than a second just now; \
                 a hook tries it again shortly"
                    .into(),
            ),
            Self::Failed(error) => Some(error.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Unseen;

    /// A reason is said when it adds something to what the index says,
    /// and an error is said in its own words.
    #[test]
    fn a_reason_is_said_when_it_adds_something() {
        assert_eq!(Unseen::Unasked.said(), None);
        assert_eq!(Unseen::Late.said(), None);
        assert_eq!(Unseen::Busy.said(), None);
        let said = |why: Unseen| why.said().unwrap_or_default();
        assert_eq!(said(Unseen::Large), "they are more than 64 MiB");
        assert!(said(Unseen::Uncompared).starts_with("Git cannot compare"));
        assert!(said(Unseen::Moving).contains("changed during each"));
        assert_eq!(said(Unseen::Failed("index: busy".into())), "index: busy");
    }
}
