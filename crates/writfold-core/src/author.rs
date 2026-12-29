//! Law W: whose word counts (#1717, RFC 2026-12-26-who-said-it).
//!
//! Pure decision kernel (called by nothing until wired in #1846/#1847):
//! - [`author`] maps a filing witness to an [`Author`] (no `--by` text enters).
//! - [`class`] and [`has_key`] are closed tables over every [`Act`] with no
//!   wildcard.
//! - [`counts`] decides whether a filed record takes part in a fold under a
//!   project's [`Policy`]; an act without a key is judged by [`default_takes`],
//!   and no policy takes an unwitnessed settlement.
//! - [`is_kept`] and [`accepts`] govern decisions whose acceptance predates
//!   recorded authorship, kept once by ID and digest.

use alloc::vec::Vec;

/// Who vouches for the act of filing one record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Witness {
    /// A harness made the call for a model.
    Harness,
    /// The operator answered yes on a box that showed this text.
    Answer,
    /// The operator sent this line themselves.
    Typed,
    /// The command ran inside a session a hook started.
    Marker,
    /// Nobody vouches.
    None,
}

/// Whose word the record is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Author {
    Model,
    Operator,
    Unwitnessed,
}

/// The author a record gets, from who vouches and nothing else.
pub fn author(witness: Witness) -> Author {
    match witness {
        Witness::Harness => Author::Model,
        Witness::Answer => Author::Operator,
        Witness::Typed => Author::Operator,
        Witness::Marker => Author::Model,
        Witness::None => Author::Unwitnessed,
    }
}

/// What a word does to an obligation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    /// It says the obligation was met.
    Meets,
    /// It says the obligation need not be met.
    SetsAside,
    /// It takes back a close.
    Reopens,
    /// It decides for the project: an acceptance, a consent.
    Decides,
    /// It settles what another session proposed.
    Settles,
}

/// Every act that files a record with an author. Closed table: a new verb
/// that writes one does not build until it has a row here, in [`class`],
/// and in [`has_key`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Act {
    Attest,
    CoverSupported,
    CoverNoneFound,
    Posted,
    Prepared,
    Accept,
    Waive,
    CoverNotApplicable,
    Skip,
    SetAside,
    Repin,
    Adopt,
    Withdraw,
    Void,
    Reopen,
    LifecycleBack,
    CoverUnsupported,
    Revise,
    Report,
    LifecycleOn,
    DecideOther,
    Propose,
    DropOwn,
    Settle,
    Close,
    AllowSecretShape,
    Publish,
    AllowPush,
}

/// The class of each act; `None` for an act that can only lower or decides
/// nothing. Exhaustive match with no wildcard.
pub fn class(act: Act) -> Option<Class> {
    match act {
        Act::Accept | Act::AllowPush => Some(Class::Decides),
        Act::Attest | Act::CoverSupported | Act::CoverNoneFound | Act::Posted | Act::Prepared => {
            Some(Class::Meets)
        }
        Act::Waive
        | Act::CoverNotApplicable
        | Act::Skip
        | Act::SetAside
        | Act::Repin
        | Act::Adopt
        | Act::AllowSecretShape
        | Act::Publish
        | Act::Withdraw
        | Act::Void => Some(Class::SetsAside),
        Act::Reopen | Act::LifecycleBack => Some(Class::Reopens),
        Act::CoverUnsupported
        | Act::Revise
        | Act::Report
        | Act::LifecycleOn
        | Act::DecideOther
        | Act::Propose
        | Act::DropOwn
        | Act::Close => None,
        Act::Settle => Some(Class::Settles),
    }
}

/// The authors a policy takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Takes {
    pub model: bool,
    pub operator: bool,
    pub unwitnessed: bool,
}

/// Default `Takes` when no policy key is written for a class.
pub fn default_takes(c: Class) -> Takes {
    match c {
        Class::Meets => Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        Class::SetsAside => Takes {
            model: false,
            operator: true,
            unwitnessed: false,
        },
        Class::Reopens => Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        Class::Decides => Takes {
            model: false,
            operator: true,
            unwitnessed: false,
        },
        Class::Settles => Takes {
            model: true,
            operator: true,
            unwitnessed: false,
        },
    }
}

/// Whether a project's policy file has a key for `act`. Exhaustive match
/// with no wildcard: an act without a key is judged by [`default_takes`].
pub fn has_key(act: Act) -> bool {
    match act {
        Act::Attest | Act::CoverSupported | Act::CoverNoneFound => true,
        Act::Waive | Act::CoverNotApplicable => true,
        Act::Skip => true,
        Act::Reopen | Act::LifecycleBack => true,
        Act::Accept => true,
        Act::Settle => true,
        Act::Posted | Act::Prepared => false,
        Act::SetAside | Act::Repin | Act::Adopt | Act::Withdraw | Act::Void => false,
        Act::AllowSecretShape | Act::Publish | Act::AllowPush => false,
        Act::CoverUnsupported | Act::Revise | Act::Report | Act::LifecycleOn | Act::DecideOther => {
            false
        }
        Act::Propose | Act::DropOwn | Act::Close => false,
    }
}

/// What no key can open: no policy takes an unwitnessed settlement.
pub fn closed(c: Class, t: Takes) -> Takes {
    match c {
        Class::Settles => Takes {
            model: t.model,
            operator: t.operator,
            unwitnessed: false,
        },
        Class::Meets | Class::SetsAside | Class::Reopens | Class::Decides => t,
    }
}

/// Project policy across the five act classes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Policy {
    pub meets: Takes,
    pub sets_aside: Takes,
    pub reopens: Takes,
    pub decides: Takes,
    pub settles: Takes,
}

/// Select the project's `Takes` entry for class `c`.
pub fn policy_for(policy: &Policy, c: Class) -> Takes {
    match c {
        Class::Meets => policy.meets,
        Class::SetsAside => policy.sets_aside,
        Class::Reopens => policy.reopens,
        Class::Decides => policy.decides,
        Class::Settles => policy.settles,
    }
}

/// The `Takes` in force for `act` of class `c`: the project's when `act`
/// has a key, else the default, closed by [`closed`].
pub fn in_force(policy: &Policy, act: Act, c: Class) -> Takes {
    let raw = if has_key(act) {
        policy_for(policy, c)
    } else {
        default_takes(c)
    };
    closed(c, raw)
}

/// Whether `t` takes `a`'s word.
pub fn takes(a: Author, t: &Takes) -> bool {
    match a {
        Author::Model => t.model,
        Author::Operator => t.operator,
        Author::Unwitnessed => t.unwitnessed,
    }
}

/// Whether a filed record of `act` with `witness` counts under `policy`.
pub fn counts(policy: &Policy, act: Act, witness: Witness) -> bool {
    match class(act) {
        None => true,
        Some(c) => {
            let t = in_force(policy, act, c);
            takes(author(witness), &t)
        }
    }
}

/// One kept decision from before authorship was recorded: its ID and the
/// digest of its bytes when the keeping was created.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeptEntry {
    pub id: Vec<u8>,
    pub digest: Vec<u8>,
}

/// A decision as read: ID, present bytes digest, whether it reads accepted,
/// and the witness on its acceptance record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Accepted {
    pub id: Vec<u8>,
    pub digest: Vec<u8>,
    pub accepted: bool,
    pub witness: Witness,
}

/// Whether `decision` is listed in `kept` with its present digest (first
/// matching ID decides, matching `List.lookup`).
pub fn is_kept(kept: &[KeptEntry], decision: &Accepted) -> bool {
    let mut i = 0;
    while i < kept.len() {
        if crate::bytes::same(&kept[i].id, &decision.id) {
            return crate::bytes::same(&kept[i].digest, &decision.digest);
        }
        i += 1;
    }
    false
}

/// Whether `decision`'s acceptance counts under `policy` and `kept`.
pub fn accepts(policy: &Policy, kept: &[KeptEntry], decision: &Accepted) -> bool {
    if !decision.accepted {
        return false;
    }
    counts(policy, Act::Accept, decision.witness) || is_kept(kept, decision)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_WITNESSES: [Witness; 5] = [
        Witness::Harness,
        Witness::Answer,
        Witness::Typed,
        Witness::Marker,
        Witness::None,
    ];

    const ALL_ACTS: [Act; 28] = [
        Act::Attest,
        Act::CoverSupported,
        Act::CoverNoneFound,
        Act::Posted,
        Act::Prepared,
        Act::Accept,
        Act::Waive,
        Act::CoverNotApplicable,
        Act::Skip,
        Act::SetAside,
        Act::Repin,
        Act::Adopt,
        Act::Withdraw,
        Act::Void,
        Act::Reopen,
        Act::LifecycleBack,
        Act::CoverUnsupported,
        Act::Revise,
        Act::Report,
        Act::LifecycleOn,
        Act::DecideOther,
        Act::Propose,
        Act::DropOwn,
        Act::Settle,
        Act::Close,
        Act::AllowSecretShape,
        Act::Publish,
        Act::AllowPush,
    ];

    fn default_policy() -> Policy {
        Policy {
            meets: default_takes(Class::Meets),
            sets_aside: default_takes(Class::SetsAside),
            reopens: default_takes(Class::Reopens),
            decides: default_takes(Class::Decides),
            settles: default_takes(Class::Settles),
        }
    }

    fn open_policy() -> Policy {
        let all = Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        };
        Policy {
            meets: all,
            sets_aside: all,
            reopens: all,
            decides: all,
            settles: all,
        }
    }

    #[test]
    fn exhaustive_laws_hold_over_all_acts_and_witnesses() {
        let def = default_policy();
        let open = open_policy();
        for w in ALL_WITNESSES {
            assert_eq!(
                author(w) == Author::Operator,
                matches!(w, Witness::Answer | Witness::Typed)
            );
            assert_eq!(
                author(w) == Author::Model,
                matches!(w, Witness::Harness | Witness::Marker)
            );
            assert_eq!(author(w) == Author::Unwitnessed, w == Witness::None);
        }
        for act in ALL_ACTS {
            for w in ALL_WITNESSES {
                if !has_key(act) {
                    assert_eq!(counts(&open, act, w), counts(&def, act, w));
                }
                if matches!(class(act), Some(Class::SetsAside | Class::Decides)) {
                    assert_eq!(
                        counts(&def, act, w),
                        matches!(w, Witness::Answer | Witness::Typed)
                    );
                }
            }
        }
        // Unwitnessed settlement never counts under any policy.
        assert!(!counts(&open, Act::Settle, Witness::None));
        assert!(counts(&open, Act::Settle, Witness::Harness));
        // Keyless acts cannot be opened by policy.
        for act in [Act::AllowPush, Act::Publish, Act::AllowSecretShape] {
            assert!(!counts(&open, act, Witness::None));
            assert!(!counts(&open, act, Witness::Harness));
            assert!(counts(&open, act, Witness::Answer));
        }
        // Kept acceptance falls out when digest changes.
        let kept = [KeptEntry {
            id: b"dec-1".to_vec(),
            digest: b"sha256:aaa".to_vec(),
        }];
        let same = Accepted {
            id: b"dec-1".to_vec(),
            digest: b"sha256:aaa".to_vec(),
            accepted: true,
            witness: Witness::None,
        };
        let moved = Accepted {
            digest: b"sha256:bbb".to_vec(),
            ..same.clone()
        };
        assert!(accepts(&def, &kept, &same));
        assert!(!accepts(&def, &kept, &moved));
        assert!(!accepts(&def, &[], &same));
    }
}
