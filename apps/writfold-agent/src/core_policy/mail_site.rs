//! Guard-rule evaluation at `mail-send` and `mail-deliver` (#1082, #1083 case 9).
use super::{CorePolicy, VIA};
use crate::refusal;
use writfold_core::{
    guard::{Decision, Fact, combine},
    native::policy::judge,
    site::Posture,
};
use writfold_harness::site::{Site, Verdict};
use writfold_kb::guard::{
    event::{Kind as EventKind, SiteEvent},
    site as guard_site,
};

pub(super) fn decide(policy: &CorePolicy, agent: u32, site: Site) -> Verdict {
    let mut event = SiteEvent::new(EventKind::Tool, VIA);
    event.tool = site.name().to_owned();
    event.session = Some(policy.session.clone());
    let cwd = policy.cwd_of(agent);
    event.cwd = Some(cwd.display().to_string());
    if agent != 0 {
        event.actor = format!("agent-{agent}");
        event.actor_type = Some("worker".to_owned());
    }
    let input = event.canonical();
    let places = (cwd.as_path(), policy.home.as_deref());
    let sited = guard_site::decide(&policy.ws, &input, places, policy.now(), Posture::Deny);
    let decided = combine(sited.decision, judge(Fact::Met, sited.posture, sited.basis));
    if decided == Decision::Pass {
        return Verdict::pass();
    }
    Verdict::deny(&refusal::reason(&sited), &refusal::next(&sited))
}
