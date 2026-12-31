//! Pure decision kernels for followed flows (#1883, #1884, #1885):
//!
//! - Flow entry and leaving (`entry_way`, `change_flow`): entering a flow
//!   only adds obligations; the model can enter a flow and cannot leave it;
//!   only the operator leaves (`flow: none`).
//! - Derived pipeline state (`step_holds`, `step_stands`, `all_hold`,
//!   `admit_with_flow`, `step_mark`): computed purely from the trace of
//!   events against present bytes (no stored cursor; moving a step's subject
//!   invalidates it immediately).
//! - Similar-places verification (`check_similar`, #1884): a cited place
//!   counts only if it exists, was among search hits, and was read at its
//!   present bytes; refusal distinguishes which failed; `none similar` needs
//!   a reason; `none found` after a cut search is partial.
//! - Guideline `applies_to` coverage (`guideline_met`, `all_guidelines_met`,
//!   #1885): a guarded write needs every matching live guideline at its
//!   present digest.
//! - Step 4 composition, host steps, and deadlock lint ([`compose`], #1886).

pub mod compose;

/// How a session entered its active flow (#1883).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Entry {
    /// Operator named `/flow`.
    Named,
    /// Declared words matched the prompt without a model.
    Matched,
    /// Triggered by a guarded read/write effect.
    Effect,
    /// Inherited from an open run already bound to a flow.
    OpenRun,
    /// No flow active (`flow: none`).
    None,
}

/// Who asks to enter or leave a flow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Actor {
    Operator,
    Model,
    Host,
}

/// Result of asking to change whether a flow is active.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transition {
    /// State unchanged.
    Keep,
    /// Entered the flow.
    Enter,
    /// Left the flow (operator only).
    Leave,
    /// Refused (non-operator attempted to leave an active flow).
    Refused,
}

/// One event in a flow trace, ordered newest-first.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepEvent {
    /// Step `0` was witnessed at the present bytes.
    Did(u32),
    /// The subject of step `0` changed.
    Moved(u32),
    /// Context window cut (compaction or clear).
    Cut,
}

/// Status-line mark derived for a step in a flow pipeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepMark {
    /// Step stands (`✓`).
    Met,
    /// First step whose prerequisites stand (`▸`).
    Current,
    /// Waiting on earlier steps (`○`).
    Pending,
}

/// Kind of similar-places statement (#1884).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimilarKind {
    /// `similar REPO:PATH:L1-L2`.
    Cited,
    /// `none similar <reason>`.
    NoneSimilar,
    /// `none found`.
    NoneFound,
}

/// Verdict on a similar-places statement (#1884).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimilarVerdict {
    /// Statement stands.
    Accepted,
    /// `none found` after a cut/truncated search: shown as partial.
    Partial,
    /// Cited place does not exist.
    MissingPlace,
    /// Cited place was not among the hits of a search in this run.
    NotInHits,
    /// Cited place was not read in this run.
    NotRead,
    /// Cited place was read, but its bytes changed since the read.
    StaleRead,
    /// `none similar` gave no reason.
    EmptyReason,
}

/// Status of one guideline relative to a guarded write (#1885).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GuidelineStatus {
    /// Whether this guideline's `applies_to` matches the written file path.
    pub matches_file: bool,
    /// Whether this guideline is live in the current context window.
    pub live: bool,
    /// Whether the loaded copy matches the guideline's present digest.
    pub digest_matches: bool,
}

/// Choose how a flow is entered (#1883). Explicit operator `flow: none`
/// overrides automatic entry; otherwise precedence is Named > OpenRun >
/// Matched > Effect > None.
pub fn entry_way(
    explicit_none: bool,
    named: bool,
    open_run: bool,
    matched: bool,
    effect: bool,
) -> Entry {
    if explicit_none {
        return Entry::None;
    }
    if named {
        return Entry::Named;
    }
    if open_run {
        return Entry::OpenRun;
    }
    if matched {
        return Entry::Matched;
    }
    if effect {
        return Entry::Effect;
    }
    Entry::None
}

/// Decide a request by `actor` to move from `active` to `want_active`.
/// Anyone may enter a flow; only the operator may leave an active flow.
pub fn change_flow(active: bool, want_active: bool, actor: Actor) -> Transition {
    if !active && want_active {
        return Transition::Enter;
    }
    if active && !want_active {
        return match actor {
            Actor::Operator => Transition::Leave,
            Actor::Model | Actor::Host => Transition::Refused,
        };
    }
    Transition::Keep
}

/// Whether `step` holds live in `trace` (newest-first): witnessed before
/// any move of its subject and before any context cut.
pub fn step_holds(step: u32, trace: &[StepEvent]) -> bool {
    let mut i = 0;
    while i < trace.len() {
        let ev = trace[i];
        match ev {
            StepEvent::Did(t) => {
                if t == step {
                    return true;
                }
            }
            StepEvent::Moved(t) => {
                if t == step {
                    return false;
                }
            }
            StepEvent::Cut => return false,
        }
        i += 1;
    }
    false
}

/// Whether `step` stands durably in `trace` (newest-first): witnessed
/// before any move of its subject, surviving context cuts.
pub fn step_stands(step: u32, trace: &[StepEvent]) -> bool {
    let mut i = 0;
    while i < trace.len() {
        let ev = trace[i];
        match ev {
            StepEvent::Did(t) => {
                if t == step {
                    return true;
                }
            }
            StepEvent::Moved(t) => {
                if t == step {
                    return false;
                }
            }
            StepEvent::Cut => {}
        }
        i += 1;
    }
    false
}

/// Whether every obligation in `owes` holds live in `trace`.
pub fn all_hold(owes: &[u32], trace: &[StepEvent]) -> bool {
    let mut i = 0;
    while i < owes.len() {
        if !step_holds(owes[i], trace) {
            return false;
        }
        i += 1;
    }
    true
}

/// Entering a flow never lets more through than before: an act passes under
/// a flow only if `base_admit` passed and every flow obligation holds.
pub fn admit_with_flow(base_admit: bool, flow_owes: &[u32], trace: &[StepEvent]) -> bool {
    base_admit && all_hold(flow_owes, trace)
}

/// Pipeline mark derived purely from `trace` (no stored cursor): `Met` if
/// `step` stands now, else `Current` if all earlier steps stand, else
/// `Pending`. Moving `step`'s subject loses `Met` immediately.
pub fn step_mark(step: u32, prior_all_met: bool, trace: &[StepEvent]) -> StepMark {
    if step_stands(step, trace) {
        return StepMark::Met;
    }
    if prior_all_met {
        StepMark::Current
    } else {
        StepMark::Pending
    }
}

/// Verify a similar-places statement (#1884), distinguishing which of the
/// three conditions (exists, in search hits, read at present bytes) failed.
pub fn check_similar(
    kind: SimilarKind,
    exists: bool,
    in_hits: bool,
    read: bool,
    bytes_match: bool,
    reason_nonempty: bool,
    search_cut: bool,
) -> SimilarVerdict {
    match kind {
        SimilarKind::Cited => {
            if !exists {
                return SimilarVerdict::MissingPlace;
            }
            if !in_hits {
                return SimilarVerdict::NotInHits;
            }
            if !read {
                return SimilarVerdict::NotRead;
            }
            if !bytes_match {
                return SimilarVerdict::StaleRead;
            }
            SimilarVerdict::Accepted
        }
        SimilarKind::NoneSimilar => {
            if !reason_nonempty {
                SimilarVerdict::EmptyReason
            } else {
                SimilarVerdict::Accepted
            }
        }
        SimilarKind::NoneFound => {
            if search_cut {
                SimilarVerdict::Partial
            } else {
                SimilarVerdict::Accepted
            }
        }
    }
}

/// Whether one guideline's obligation is met for a guarded write (#1885):
/// unmatched guidelines are not owed; matching guidelines must be live and
/// at their present digest.
pub fn guideline_met(g: GuidelineStatus) -> bool {
    !g.matches_file || (g.live && g.digest_matches)
}

/// Whether every live guideline matching the written file is loaded at its
/// present version (#1885).
pub fn all_guidelines_met(items: &[GuidelineStatus]) -> bool {
    let mut i = 0;
    while i < items.len() {
        if !guideline_met(items[i]) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_entry_and_leaving_laws() {
        assert_eq!(entry_way(true, true, true, true, true), Entry::None);
        assert_eq!(entry_way(false, true, true, true, true), Entry::Named);
        assert_eq!(entry_way(false, false, true, true, true), Entry::OpenRun);
        assert_eq!(entry_way(false, false, false, true, true), Entry::Matched);
        assert_eq!(entry_way(false, false, false, false, true), Entry::Effect);
        assert_eq!(entry_way(false, false, false, false, false), Entry::None);

        assert_eq!(change_flow(false, true, Actor::Model), Transition::Enter);
        assert_eq!(change_flow(false, true, Actor::Operator), Transition::Enter);
        assert_eq!(change_flow(true, false, Actor::Model), Transition::Refused);
        assert_eq!(change_flow(true, false, Actor::Host), Transition::Refused);
        assert_eq!(change_flow(true, false, Actor::Operator), Transition::Leave);
        assert_eq!(change_flow(true, true, Actor::Model), Transition::Keep);
    }

    #[test]
    fn derived_pipeline_and_monotone_restriction() {
        let trace = [StepEvent::Did(1), StepEvent::Did(2)];
        assert!(admit_with_flow(true, &[1, 2], &trace));
        assert!(!admit_with_flow(false, &[1, 2], &trace));
        assert_eq!(step_mark(1, true, &trace), StepMark::Met);

        let moved = [StepEvent::Moved(1), StepEvent::Did(1)];
        assert!(!step_holds(1, &moved));
        assert!(!step_stands(1, &moved));
        assert_eq!(step_mark(1, true, &moved), StepMark::Current);
        assert_eq!(step_mark(1, false, &moved), StepMark::Pending);

        let cut = [StepEvent::Cut, StepEvent::Did(1)];
        assert!(!step_holds(1, &cut));
        assert!(step_stands(1, &cut));
    }

    #[test]
    fn similar_and_guidelines() {
        assert_eq!(
            check_similar(SimilarKind::Cited, false, true, true, true, false, false),
            SimilarVerdict::MissingPlace
        );
        assert_eq!(
            check_similar(SimilarKind::Cited, true, false, true, true, false, false),
            SimilarVerdict::NotInHits
        );
        assert_eq!(
            check_similar(SimilarKind::Cited, true, true, false, true, false, false),
            SimilarVerdict::NotRead
        );
        assert_eq!(
            check_similar(SimilarKind::Cited, true, true, true, false, false, false),
            SimilarVerdict::StaleRead
        );
        assert_eq!(
            check_similar(SimilarKind::Cited, true, true, true, true, false, false),
            SimilarVerdict::Accepted
        );
        assert_eq!(
            check_similar(
                SimilarKind::NoneSimilar,
                false,
                false,
                false,
                false,
                false,
                false
            ),
            SimilarVerdict::EmptyReason
        );
        assert_eq!(
            check_similar(
                SimilarKind::NoneFound,
                false,
                false,
                false,
                false,
                false,
                true
            ),
            SimilarVerdict::Partial
        );

        let ok = [
            GuidelineStatus {
                matches_file: true,
                live: true,
                digest_matches: true,
            },
            GuidelineStatus {
                matches_file: false,
                live: false,
                digest_matches: false,
            },
        ];
        assert!(all_guidelines_met(&ok));
        let stale = [GuidelineStatus {
            matches_file: true,
            live: true,
            digest_matches: false,
        }];
        assert!(!all_guidelines_met(&stale));
    }
}
