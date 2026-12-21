//! The census of hook sites (RFC 2026-12-19-site-census, #708): a guard
//! that did not run must not look like a guard that passed. Every hook
//! event leaves a mark for the session; the marks a session left imply
//! others; an implied mark nobody left is a hole.
//!
//! The marks are [`Mark`]s: a site (`session-start`, `stop`, ...), or a
//! `pre` or `post` of one tool (tools are numbered by the caller). The
//! implication table is [`implied_by`]:
//!
//! | A present mark | implies |
//! |---|---|
//! | any mark | `site session-start` |
//! | `post <tool>` | `pre <tool>` (a call ran unjudged) |
//! | `site post-compact` | `site pre-compact` |
//! | `site subagent-stop` | `site subagent-start` |
//!
//! [`implied`] lists each implied mark once, in the order the marks were
//! left; [`holes`] keeps the ones no mark covers. This is law U over a
//! listing (`Calculus.owedOf`): the implied marks are the listing, the
//! present marks the cover, and a mark nothing implies fills no hole.
//! Representation: a plain list without repeats (a sorted set would add an
//! order the laws do not need), so the laws are membership laws
//! (`Calculus.Census.holes_mem_iff`).
//!
//! Writing and reading the marks file, the numbering of tools and the
//! reports are the caller's (tested). In the Charon `start_from` list;
//! `proofs/Writfold/Census.lean` proves every function for every input.
use crate::guard::Fact;
use crate::guard::require::Looked;
use alloc::vec::Vec;

/// What a mark is about.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A hook site (the id is one of the `SITE_*` numbers).
    Site,
    /// A `pre` of one tool (the id is the tool's number).
    Pre,
    /// A `post` of one tool.
    Post,
}

/// One mark a session left.
#[derive(Clone, Copy)]
pub struct Mark {
    pub kind: Kind,
    pub id: u32,
}

/// `session-start`.
pub const SITE_SESSION_START: u32 = 0;
/// `pre-compact`.
pub const SITE_PRE_COMPACT: u32 = 1;
/// `post-compact`.
pub const SITE_POST_COMPACT: u32 = 2;
/// `subagent-start`.
pub const SITE_SUBAGENT_START: u32 = 3;
/// `subagent-stop`.
pub const SITE_SUBAGENT_STOP: u32 = 4;
/// `stop`.
pub const SITE_STOP: u32 = 5;

/// Whether two marks are the same mark.
pub fn same(a: Mark, b: Mark) -> bool {
    let kinds = matches!(
        (a.kind, b.kind),
        (Kind::Site, Kind::Site) | (Kind::Pre, Kind::Pre) | (Kind::Post, Kind::Post)
    );
    kinds && a.id == b.id
}

/// What one present mark implies besides the session start: the table.
pub fn implied_by(present: Mark) -> Option<Mark> {
    match present.kind {
        Kind::Post => Some(Mark {
            kind: Kind::Pre,
            id: present.id,
        }),
        Kind::Pre => None,
        Kind::Site => {
            if present.id == SITE_POST_COMPACT {
                Some(Mark {
                    kind: Kind::Site,
                    id: SITE_PRE_COMPACT,
                })
            } else if present.id == SITE_SUBAGENT_STOP {
                Some(Mark {
                    kind: Kind::Site,
                    id: SITE_SUBAGENT_START,
                })
            } else {
                None
            }
        }
    }
}

/// Whether `mark` is among `marks`.
pub fn has(marks: &[Mark], mark: Mark) -> bool {
    let mut i = 0;
    while i < marks.len() {
        if same(marks[i], mark) {
            return true;
        }
        i += 1;
    }
    false
}

/// The marks the present ones imply, each once: the session start when any
/// mark is present, then what [`implied_by`] says of each present mark in
/// turn. A session with no mark implies nothing.
pub fn implied(present: &[Mark]) -> Vec<Mark> {
    let mut out = Vec::new();
    // A slice never has `usize::MAX` elements of a type with a size; the
    // guard makes the function total without an assumption about that.
    if present.is_empty() || present.len() == usize::MAX {
        return out;
    }
    out.push(Mark {
        kind: Kind::Site,
        id: SITE_SESSION_START,
    });
    let mut i = 0;
    while i < present.len() {
        if let Some(mark) = implied_by(present[i])
            && !has(&out, mark)
        {
            out.push(mark);
        }
        i += 1;
    }
    out
}

/// The holes: the implied marks no present mark covers.
pub fn holes(present: &[Mark]) -> Vec<Mark> {
    let listed = implied(present);
    let mut out = Vec::new();
    let mut i = 0;
    while i < listed.len() {
        if !has(present, listed[i]) {
            out.push(listed[i]);
        }
        i += 1;
    }
    out
}

/// How a caller names the session whose census it asks for.
#[derive(Clone, Copy)]
pub enum Session {
    /// The event or the caller names a session.
    Named,
    /// No session is named and the caller runs in an agent host's shell.
    Unnamed,
    /// No session is named and nothing says an agent host is here.
    NoAgent,
}

/// `sites.whole` (RFC 2026-12-19-sites-whole): met for a named session
/// whose marks were read and that has its session-start mark and no hole;
/// unmet on a hole or a missing start mark; unknown when the marks were not
/// read whole, or when an agent's shell names no session. `NoAgent` is met:
/// nothing was owed a site. `holes` is the length of [`holes`].
pub fn whole_fact(session: Session, marks: Looked, started: bool, holes: usize) -> Fact {
    match session {
        Session::NoAgent => Fact::Met,
        Session::Unnamed => Fact::Unknown,
        Session::Named => match marks {
            Looked::Read => {
                if started && holes == 0 {
                    Fact::Met
                } else {
                    Fact::Unmet
                }
            }
            Looked::Failed => Fact::Unknown,
            Looked::No => Fact::Unknown,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn site(id: u32) -> Mark {
        Mark {
            kind: Kind::Site,
            id,
        }
    }
    fn pre(id: u32) -> Mark {
        Mark {
            kind: Kind::Pre,
            id,
        }
    }
    fn post(id: u32) -> Mark {
        Mark {
            kind: Kind::Post,
            id,
        }
    }
    fn ids(marks: &[Mark]) -> Vec<(u8, u32)> {
        marks
            .iter()
            .map(|m| {
                let k = match m.kind {
                    Kind::Site => 0,
                    Kind::Pre => 1,
                    Kind::Post => 2,
                };
                (k, m.id)
            })
            .collect()
    }

    #[test]
    fn an_empty_session_implies_nothing_and_has_no_hole() {
        assert!(implied(&[]).is_empty());
        assert!(holes(&[]).is_empty());
    }

    #[test]
    fn any_mark_implies_a_session_start_and_a_post_a_pre() {
        assert_eq!(ids(&holes(&[pre(7)])), vec![(0, SITE_SESSION_START)]);
        let got = holes(&[post(7), post(7), post(8)]);
        assert_eq!(ids(&got), vec![(0, SITE_SESSION_START), (1, 7), (1, 8)]);
        let whole = [site(SITE_SESSION_START), pre(7), post(7)];
        assert!(holes(&whole).is_empty());
    }

    #[test]
    fn a_compact_or_a_subagent_stop_implies_its_start() {
        let got = holes(&[site(SITE_SESSION_START), site(SITE_POST_COMPACT)]);
        assert_eq!(ids(&got), vec![(0, SITE_PRE_COMPACT)]);
        let got = holes(&[site(SITE_SESSION_START), site(SITE_SUBAGENT_STOP)]);
        assert_eq!(ids(&got), vec![(0, SITE_SUBAGENT_START)]);
        let stop = holes(&[site(SITE_SESSION_START), site(SITE_STOP)]);
        assert!(stop.is_empty());
    }

    #[test]
    fn a_mark_nothing_implies_fills_no_hole() {
        let base = [site(SITE_SESSION_START), post(1)];
        assert_eq!(ids(&holes(&base)), vec![(1, 1)]);
        let more = [site(SITE_SESSION_START), post(1), pre(2), site(SITE_STOP)];
        assert_eq!(ids(&holes(&more)), vec![(1, 1)]);
    }

    fn looked(i: u8) -> Looked {
        match i {
            0 => Looked::Read,
            1 => Looked::Failed,
            _ => Looked::No,
        }
    }

    #[test]
    fn whole_is_met_only_for_a_named_read_session_without_hole_or_missing_start() {
        for m in 0u8..3 {
            for started in [true, false] {
                for holes in [0usize, 1] {
                    let want = match m {
                        0 if started && holes == 0 => Fact::Met,
                        0 => Fact::Unmet,
                        _ => Fact::Unknown,
                    };
                    assert_eq!(whole_fact(Session::Named, looked(m), started, holes), want);
                    assert_eq!(
                        whole_fact(Session::Unnamed, looked(m), started, holes),
                        Fact::Unknown
                    );
                    assert_eq!(
                        whole_fact(Session::NoAgent, looked(m), started, holes),
                        Fact::Met
                    );
                }
            }
        }
    }
}
