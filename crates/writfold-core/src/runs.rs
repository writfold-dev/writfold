//! What `kb runs` shows and when its list may claim to be complete (#98).
//! A run's effective state is `open` or `closed` (the vocabulary Writfold
//! and the prototype share) or some other word, kept as authored. `--open`
//! hides only a run known to be closed: a state outside the vocabulary is
//! never taken as closed, and it is never shown as an ordinary run either,
//! but flagged. The list is complete only when every run directory has a
//! readable, unique `manifest.json`: a directory under `runs/` without one
//! is a run the list cannot show. Translated and proved
//! (`proofs/Writfold/Runs.lean`); reading the state word, the sidecar and
//! the index is tested IO in `writfold-kb`. `keyed` (#241) says which run
//! a key names.

/// A run's effective state, classified.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Open,
    Closed,
    /// Any other word (`done`, `parked`, …), kept as authored.
    Other,
}

/// How one run appears in a `runs` listing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// Left out (`--open` and the run is closed).
    Hidden,
    /// Listed with its state.
    Listed,
    /// Listed and flagged: its state is outside the vocabulary.
    Flagged,
}

/// How a run in `state` appears, `open_only` for `--open`.
pub fn shown(state: State, open_only: bool) -> Shown {
    match state {
        State::Closed => {
            if open_only {
                Shown::Hidden
            } else {
                Shown::Listed
            }
        }
        State::Open => Shown::Listed,
        State::Other => Shown::Flagged,
    }
}

/// Whether the run list may claim `coverage=complete`: no manifest under
/// `runs/<id>/` is unreadable (unparsable or a duplicate `run_id`) and no
/// run directory lacks a manifest.
pub fn complete(unreadable: usize, no_manifest: usize) -> bool {
    unreadable == 0 && no_manifest == 0
}

/// Which run a key names (law R, `Calculus.resolve`, #241): the open runs
/// that carry the key are the candidates, all at one level, each offering
/// itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keyed {
    /// No open run carries the key: create one.
    New,
    /// Exactly one does: continue it.
    Existing,
    /// More than one does: refuse and name them, never choose.
    Ambiguous,
}

/// The run `open_with_key` open runs carrying one key name.
pub fn keyed(open_with_key: usize) -> Keyed {
    if open_with_key == 0 {
        Keyed::New
    } else if open_with_key == 1 {
        Keyed::Existing
    } else {
        Keyed::Ambiguous
    }
}

#[cfg(test)]
mod tests {
    use super::{Keyed, Shown, State, complete, keyed, shown};

    #[test]
    fn two_open_runs_with_one_key_are_never_chosen_between() {
        assert_eq!(keyed(0), Keyed::New);
        assert_eq!(keyed(1), Keyed::Existing);
        assert_eq!(keyed(2), Keyed::Ambiguous);
        assert_eq!(keyed(usize::MAX), Keyed::Ambiguous);
    }

    #[test]
    fn open_hides_only_a_closed_run() {
        assert_eq!(shown(State::Closed, true), Shown::Hidden);
        assert_eq!(shown(State::Closed, false), Shown::Listed);
        assert_eq!(shown(State::Open, true), Shown::Listed);
        assert_eq!(shown(State::Other, true), Shown::Flagged);
        assert_eq!(shown(State::Other, false), Shown::Flagged);
    }

    #[test]
    fn a_directory_without_manifest_makes_the_list_partial() {
        assert!(complete(0, 0));
        assert!(!complete(0, 1));
        assert!(!complete(2, 0));
    }
}
