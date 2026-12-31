//! Building and refreshing the `session-start` packet (#984).
use super::{CorePolicy, REPORTING, start_packet};
use serde_json::json;
use writfold_kb::guard::ledger;

/// Build a fresh `session-start` packet from the KB as it stands now (#984).
pub(super) fn build_start_packet(policy: &CorePolicy) -> Option<String> {
    let input = json!({"hook_event_name": "SessionStart", "session_id": policy.session,
        "cwd": policy.cwd.display().to_string(), "source": "startup"});
    let env = writfold_kb::hook::HookEnv {
        kb: Some(policy.ws.root.clone()),
        cwd: policy.cwd.clone(),
        now: Some(policy.now()),
        home: policy.home.clone(),
    };
    let out = writfold_kb::hook::run("session-start", &input.to_string(), &env);
    start_packet(&out.stdout).map(|text| match policy.reports_off {
        true => text,
        false => format!("{text}\n{REPORTING}"),
    })
}

/// Record a host ledger line noting that the start packet was rebuilt after a cut (#984).
pub(super) fn record_start_refresh(policy: &mut CorePolicy, text: &str) {
    let Some(path) = ledger::path(&policy.ws, &policy.session) else {
        return;
    };
    let mut line = writfold_kb::guard::event::SiteEvent::new(
        writfold_kb::guard::event::Kind::Tool,
        super::super::VIA,
    );
    line.event = "post-compact";
    line.tool = "session-start".to_owned();
    line.subject = Some("session-start".to_owned());
    line.session = Some(policy.session.clone());
    line.cwd = Some(policy.cwd.display().to_string());
    line.actor_type = Some("host".to_owned());
    let mut json = ledger::line(&line, policy.now(), super::super::VIA, &policy.cwd);
    json["digest"] = crate::digest::of_text(text).into();
    if ledger::append(&path, &json).is_ok() {
        policy.recorded = policy.recorded.saturating_add(1);
        let _ = policy.names.next_record(0);
    }
}
