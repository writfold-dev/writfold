//! The command has ended, but its return is still ahead of the answer.
use super::*;

#[test]
fn a_stop_after_command_return_can_still_withdraw_the_deferred_answer() {
    let (log, events) = deferred(true, true);
    assert!(before(&log, "run ends", "stop"), "{:?}", log.rows());
    assert!(
        log.at("withdrawn 2").is_some() && log.at("landed 2").is_none(),
        "{:?}",
        log.rows()
    );
    assert!(
        !events.iter().any(|e| matches!(
            e,
            Event::ModelUsage { agent: QUICK, .. }
                | Event::ModelText { agent: QUICK, .. }
                | Event::ModelCalls { agent: QUICK, .. }
        )),
        "{events:?}"
    );
}
