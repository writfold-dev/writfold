//! Pre-performer TOCTOU stamp re-check helper for `drive/running.rs` (#1741).
use super::apply_starting;
use crate::{
    drive::{Driver, Ports},
    engine::{AtStart, Engine, recheck},
    event::View,
    tool::Call,
};
use writfold_core::guard::Decision;
use writfold_core::native::verdict::VerdictAction;

pub(super) fn recheck_before_start(
    driver: &mut Driver,
    call: &Call,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    shown: &mut Vec<View>,
) -> Option<AtStart> {
    if let Some(pending) = driver.stamps.remove(&call.id) {
        recheck::attach_policy_stamps(engine, call.agent, call.id, pending);
    }
    let policy_stamps = recheck::policy_stamps(engine, call);
    let policy_now = ports.policy.resample(&policy_stamps);
    let check = recheck::evaluate(engine, call, &policy_now);
    if check.action == VerdictAction::Start {
        if let Some(allowed) = recheck::cached_allowed(engine, call) {
            return Some(AtStart::Start(allowed));
        }
        return Some(engine.at_start(call));
    }
    if check.approval_voided {
        recheck::void_approval(engine, call);
    }
    if check.policy_moved {
        let fresh = ports.policy.consult(crate::port::Asked {
            site: recheck::call_site(call),
            agent: call.agent,
            call: Some(call),
            outcome: None,
            said: None,
        });
        match fresh.decision.word() {
            Decision::Deny => {
                let reason = if fresh.reason.is_empty() {
                    "refused on pre-start re-check: policy changed since judgement".to_owned()
                } else {
                    fresh.reason
                };
                return Some(AtStart::Refuse(reason));
            }
            Decision::Ask if !recheck::has_valid_approval(engine, call) => {
                recheck::note_reasked(engine, call);
                apply_starting(driver, call, engine, ports, shown);
                return None;
            }
            Decision::Pass | Decision::Ask => {
                let updated = ports.policy.read_stamps(call.agent, call);
                recheck::refresh(engine, call, updated, None);
            }
        }
    }
    Some(engine.at_start(call))
}
