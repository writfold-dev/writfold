//! A folder under home that commands are shown because the operator said
//! yes (#956, `proofs/Calculus/ToolRoot.lean`). The host finds the folder,
//! measures what it holds and keeps the answers; these kernels decide
//! whether it is offered and whether it is bound.
//!
//! Laws (each a theorem in `Calculus.ToolRoot`, linked by `*_implements`):
//! - `bound_needs_yes`: a folder is bound only after the operator's yes for
//!   that exact folder.
//! - `refused_never_bound`: a folder the operator never said yes to, however
//!   often it was refused, is not bound.
//! - `unfit_never_bound`, `unfit_never_offered`: the home folder, a folder
//!   that holds it or the work tree, and one that holds a sign-in are never
//!   offered and never bound, whatever was said.
//! - `asked_once`: once there is an answer about a folder it is not offered
//!   again.
//! - `no_operator_never_offers`: with no operator nothing is asked.

/// What the operator has said about one exact folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Heard {
    Nothing,
    Yes,
    No,
}

/// Whether a folder may be shown to commands at all.
pub fn fit(holds_home: bool, holds_tree: bool, holds_sign_in: bool) -> bool {
    if holds_home {
        return false;
    }
    !holds_tree && !holds_sign_in
}

/// What is heard about a folder after one answer. `about` says whether the
/// answer named this exact folder; an answer about another changes nothing.
pub fn hear(before: Heard, about: bool, yes: bool) -> Heard {
    if !about {
        return before;
    }
    if yes { Heard::Yes } else { Heard::No }
}

/// Whether the operator is asked about a folder.
pub fn offers(present: bool, fit: bool, heard: Heard) -> bool {
    match heard {
        Heard::Nothing => present && fit,
        Heard::Yes | Heard::No => false,
    }
}

/// Whether a folder is bound.
pub fn binds(fit: bool, heard: Heard) -> bool {
    match heard {
        Heard::Yes => fit,
        Heard::Nothing | Heard::No => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{Heard, binds, fit, hear, offers};

    #[test]
    fn only_a_yes_for_this_folder_binds_it() {
        let after = |answers: &[(bool, bool)]| {
            answers.iter().fold(Heard::Nothing, |heard, (about, yes)| {
                hear(heard, *about, *yes)
            })
        };
        assert!(binds(true, after(&[(true, true)])));
        assert!(!binds(true, after(&[])));
        assert!(!binds(true, after(&[(false, true)])));
        assert!(!binds(true, after(&[(true, false), (false, true)])));
        assert!(!binds(false, after(&[(true, true)])));
    }

    #[test]
    fn home_the_tree_and_a_sign_in_are_unfit() {
        assert!(fit(false, false, false));
        assert!(!fit(true, false, false));
        assert!(!fit(false, true, false));
        assert!(!fit(false, false, true));
    }

    #[test]
    fn asked_once_and_only_an_operator() {
        assert!(offers(true, true, Heard::Nothing));
        assert!(!offers(false, true, Heard::Nothing));
        assert!(!offers(true, false, Heard::Nothing));
        assert!(!offers(true, true, Heard::No));
        assert!(!offers(true, true, Heard::Yes));
    }
}
