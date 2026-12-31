//! Verdict read-stamp re-check before a performer starts (#1741).
//!
//! Pure engine-side stamp tracking and comparison using the five proved
//! `writfold_core::native::verdict` kernels:
//! - `cell_unchanged`: whether what the operator was shown moved.
//! - `approval_holds`: whether a prior operator approval still holds.
//! - `all_unchanged`: whether every Core-site policy stamp still holds.
//! - `check_stamps`: whether every engine authority stamp still holds.
//! - `recheck`: whether the performer may start or the call must be judged again.
use super::Engine;
use crate::id::{AgentId, CallId};
use crate::site::{CellStamp, Site};
use crate::tool::{Allowed, Call, Kind};
use writfold_core::native::approval::Mode;
use writfold_core::native::verdict::{
    ReadStamp, VerdictAction, all_unchanged, approval_holds, cell_unchanged, check_stamps, recheck,
};

/// Verdict stamps kept on each [`super::Held`] call until its performer starts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct VerdictStamps {
    /// Policy-reported cells read when the verdict was made.
    pub policy: Vec<CellStamp>,
    /// Engine cells read at judgement: `[mode, standings, approvals, writer, may_write]`.
    pub engine_at_judgement: Vec<u64>,
    /// Fingerprint of what the operator was shown for this call.
    pub shown_at_judgement: u64,
    /// True if an operator approval was revoked after this call was judged.
    pub revoked: bool,
    /// Cached permit captured when the verdict passed and no stamp had moved.
    pub cached_allowed: Option<Allowed>,
}

/// Detailed result of re-checking a call's verdict stamps right before start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RecheckResult {
    pub action: VerdictAction,
    pub policy_moved: bool,
    pub engine_moved: bool,
    pub approval_voided: bool,
}

/// Deterministic FNV-1a 64-bit hash for pure cell fingerprinting.
pub(crate) fn fnv_str(hash: &mut u64, text: &str) {
    for &byte in text.as_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x1000_0000_01b3);
}

fn fnv_u64(hash: &mut u64, val: u64) {
    for byte in val.to_le_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn mode_code(mode: Mode) -> u64 {
    match mode {
        Mode::Confirm => 1,
        Mode::Auto => 2,
        Mode::Flow => 3,
        Mode::Open => 4,
    }
}

/// Pure fingerprint of what the operator was shown for `call`.
pub(crate) fn shown_digest(engine: &Engine, call: &Call) -> u64 {
    let mut h = FNV_OFFSET;
    fnv_str(&mut h, &call.tool);
    fnv_str(&mut h, &call.subject);
    fnv_str(&mut h, &call.args);
    fnv_str(&mut h, &engine.digest.of(call));
    if let Some(plan) = call.commit.as_deref() {
        if let Some(branch) = &plan.branch {
            fnv_str(&mut h, branch);
        }
        if let Some(parent) = &plan.parent {
            fnv_str(&mut h, parent);
        }
        for (path, diff) in &plan.files {
            fnv_str(&mut h, path);
            fnv_str(&mut h, diff);
        }
    }
    h
}

/// Pure snapshot of the engine cells a verdict reads: mode, standings,
/// session approvals, shared-tree writer, and agent write standing.
pub(crate) fn engine_snapshot(engine: &Engine, call: &Call) -> Vec<u64> {
    let mode = mode_code(engine.mode());
    let mut standings = FNV_OFFSET;
    for said in engine.standings.statements() {
        fnv_str(&mut standings, &format!("{said:?}"));
    }
    let mut approvals = FNV_OFFSET;
    for session in &engine.answers {
        fnv_u64(&mut approvals, session.id);
    }
    let writer = engine
        .writer
        .map_or(0, |a| u64::from(a.0).saturating_add(1));
    let may_write = u64::from(engine.may_write(call.agent));
    vec![mode, standings, approvals, writer, may_write]
}

/// Record engine + shown stamps when a call's judgement verdict arrives.
pub(crate) fn record_on_verdict(engine: &mut Engine, agent: AgentId, pos: usize, passed: bool) {
    let Some((call, answered)) = engine
        .agents
        .get(&agent)
        .and_then(|s| s.calls.get(pos))
        .map(|h| (h.call.clone(), h.answered))
    else {
        return;
    };
    let snap = engine_snapshot(engine, &call);
    let shown = shown_digest(engine, &call);
    let allowed = passed.then(|| engine.allowed_for(&call, answered));
    if let Some(held) = engine
        .agents
        .get_mut(&agent)
        .and_then(|s| s.calls.get_mut(pos))
    {
        held.verdict_stamps.engine_at_judgement = snap;
        held.verdict_stamps.shown_at_judgement = shown;
        held.verdict_stamps.revoked = false;
        held.verdict_stamps.cached_allowed = allowed;
    }
}

/// Update stamps and cached permit right after the operator approves a call.
pub(crate) fn record_approved(engine: &mut Engine, agent: AgentId, pos: usize) {
    record_on_verdict(engine, agent, pos, true);
}

/// Attach policy-reported stamps captured during `Policy::consult`.
pub(crate) fn attach_policy_stamps(
    engine: &mut Engine,
    agent: AgentId,
    call_id: CallId,
    stamps: Vec<CellStamp>,
) {
    if let Some(state) = engine.agents.get_mut(&agent)
        && let Some(held) = state.calls.iter_mut().find(|h| h.call.id == call_id)
    {
        held.verdict_stamps.policy = stamps;
    }
}

/// Mark live held calls as having a revoked approval after `Event::Revoke`.
pub(crate) fn mark_revoked(engine: &mut Engine) {
    for state in engine.agents.values_mut() {
        for held in &mut state.calls {
            held.verdict_stamps.revoked = true;
            held.verdict_stamps.cached_allowed = None;
        }
    }
}

/// Read the policy stamps recorded for `call`.
pub(crate) fn policy_stamps(engine: &Engine, call: &Call) -> Vec<CellStamp> {
    engine
        .record(call)
        .map(|h| h.verdict_stamps.policy.clone())
        .unwrap_or_default()
}

/// Return the cached permit if valid and no stamp moved.
pub(crate) fn cached_allowed(engine: &Engine, call: &Call) -> Option<Allowed> {
    engine
        .record(call)
        .and_then(|h| h.verdict_stamps.cached_allowed.clone())
}

/// Pure preview of what `call` holds without re-consulting policy (#1748).
pub(crate) fn preview_allowed(engine: &Engine, call: &Call) -> Allowed {
    if let Some(cached) = cached_allowed(engine, call) {
        return cached;
    }
    let answered = engine.record(call).is_some_and(|h| h.answered);
    engine.allowed_for(call, answered)
}

/// Compare every cell the verdict read against its value at performer start
/// using the five proved `writfold_core::native::verdict` kernels (#1741).
pub(crate) fn evaluate(engine: &Engine, call: &Call, policy_now: &[u64]) -> RecheckResult {
    let Some(held) = engine.record(call) else {
        return RecheckResult {
            action: recheck(true),
            policy_moved: true,
            engine_moved: true,
            approval_voided: false,
        };
    };
    let stamps = &held.verdict_stamps;
    let policy_read: Vec<ReadStamp> = stamps
        .policy
        .iter()
        .enumerate()
        .map(|(i, s)| ReadStamp {
            at_judgement: s.at_judgement,
            at_start: policy_now.get(i).copied().unwrap_or(s.at_judgement ^ 1),
        })
        .collect();
    let policy_ok = all_unchanged(&policy_read);
    let eng_now = engine_snapshot(engine, call);
    let engine_read: Vec<ReadStamp> = stamps
        .engine_at_judgement
        .iter()
        .enumerate()
        .map(|(i, &at_j)| ReadStamp {
            at_judgement: at_j,
            at_start: eng_now.get(i).copied().unwrap_or(at_j ^ 1),
        })
        .collect();
    let engine_action = check_stamps(&engine_read);
    let engine_moved = engine_action == VerdictAction::Rejudge;
    let shown_now = shown_digest(engine, call);
    let shown_changed =
        stamps.shown_at_judgement != 0 && !cell_unchanged(stamps.shown_at_judgement, shown_now);
    let approval_voided =
        (held.answered || stamps.revoked) && !approval_holds(shown_changed, stamps.revoked);
    let any_changed = !policy_ok || engine_moved || approval_voided;
    let action = recheck(any_changed);
    RecheckResult {
        action,
        policy_moved: !policy_ok,
        engine_moved,
        approval_voided,
    }
}

/// Void a prior operator approval whose shown cell moved or was revoked.
pub(crate) fn void_approval(engine: &mut Engine, call: &Call) {
    if let Some(state) = engine.agents.get_mut(&call.agent)
        && let Some(held) = state.calls.iter_mut().find(|h| h.call.id == call.id)
    {
        held.answered = false;
        held.answers.clear();
        held.verdict_stamps.revoked = false;
        held.verdict_stamps.cached_allowed = None;
    }
}

/// Refresh stored stamps after a re-judgement passes.
pub(crate) fn refresh(
    engine: &mut Engine,
    call: &Call,
    policy: Vec<CellStamp>,
    allowed: Option<Allowed>,
) {
    let snap = engine_snapshot(engine, call);
    let shown = shown_digest(engine, call);
    if let Some(state) = engine.agents.get_mut(&call.agent)
        && let Some(held) = state.calls.iter_mut().find(|h| h.call.id == call.id)
    {
        held.verdict_stamps = VerdictStamps {
            policy,
            engine_at_judgement: snap,
            shown_at_judgement: shown,
            revoked: false,
            cached_allowed: allowed,
        };
    }
}

/// Mark that a re-consulted rule now asks about `call`.
pub(crate) fn note_reasked(engine: &mut Engine, call: &Call) {
    if let Some(state) = engine.agents.get_mut(&call.agent)
        && let Some(held) = state.calls.iter_mut().find(|h| h.call.id == call.id)
    {
        held.ruled = true;
        held.verdict_stamps.cached_allowed = None;
    }
}

/// Whether `call` still holds an unrevoked operator approval.
pub(crate) fn has_valid_approval(engine: &Engine, call: &Call) -> bool {
    engine
        .record(call)
        .is_some_and(|h| h.answered && !h.verdict_stamps.revoked)
}

/// The pre-execution policy site for `call`.
pub(crate) fn call_site(call: &Call) -> Site {
    match call.kind {
        Kind::Publish | Kind::Commit | Kind::Push | Kind::Forward => Site::Publish,
        _ => Site::PreTool,
    }
}

#[cfg(test)]
mod tests;
