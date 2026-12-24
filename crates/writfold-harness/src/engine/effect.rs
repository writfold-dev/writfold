//! What a call does, for the grants (#478), and the site that judges it.
use super::Engine;
use crate::{
    id::AgentId,
    site::Site,
    tool::{Call, Kind},
};
use writfold_core::native::grants::{self, Class, Effect, Verb};

/// The site that judges a call before it runs.
pub(super) fn gate(held: &super::Held) -> Site {
    let call = &held.call;
    // A commit or a push typed into `run` is judged where a publish is.
    let declared = held.wants.as_ref().and_then(|said| said.as_ref().ok());
    #[cfg(test)]
    let stand_in = super::tests::declared::of(call);
    #[cfg(test)]
    let declared = Some(declared.map_or(&stand_in, |wants| &**wants));
    let publishes = declared.is_some_and(|wants| {
        crate::standings::reaches_in(&wants.must).contains(&crate::standings::Reach::Publish)
    });
    if publishes && call.kind == Kind::Shell {
        return Site::Publish;
    }
    match call.kind {
        Kind::Skill => Site::SkillLoad,
        Kind::Spawn => Site::SubagentStart,
        Kind::Mail => Site::MailSend,
        Kind::Deliver => Site::Deliver,
        // A commit is judged where one typed into a shell is (#853).
        Kind::Publish | Kind::Commit => Site::Publish,
        Kind::Read
        | Kind::Write
        | Kind::Shell
        | Kind::Kb
        | Kind::Ask
        | Kind::Web
        | Kind::Report
        | Kind::Worktree => Site::PreTool,
    }
}

/// What a call does, for the grants: its kind's effect and, for `kb`, its
/// verb's (the host's reading of a verb line; the kernel's is `effect_of`).
pub(crate) fn of(call: &Call) -> Effect {
    // A web fetch is a network effect, held only by an agent whose profile
    // lists it (#677); the host's reading, the grants' kernel is `allows`.
    if call.kind == Kind::Web {
        return Effect::Network;
    }
    // A draft is the host's file outside the work tree: whoever may read may
    // report what they read (#889).
    if call.kind == Kind::Report {
        return Effect::Read;
    }
    let class = match call.kind {
        Kind::Read => Class::Read,
        Kind::Write | Kind::Worktree => Class::Write,
        Kind::Shell => Class::Shell,
        Kind::Kb => Class::Kb,
        Kind::Skill => Class::Skill,
        Kind::Spawn => Class::Spawn,
        Kind::Mail => Class::Mail,
        Kind::Ask => Class::Ask,
        Kind::Deliver => Class::Deliver,
        Kind::Publish => Class::Publish,
        Kind::Commit => Class::Commit,
        Kind::Web => Class::Ask,
        Kind::Report => Class::Read,
    };
    // The `kb` tool drops quotes from its words, so they are dropped here.
    let first = call.subject.split_whitespace().next();
    let verb = match first.map(|word| word.replace(['"', '\''], "")).as_deref() {
        Some("gate") => Verb::Gate,
        Some("plan" | "checkpoint") => Verb::Plan,
        _ => Verb::Read,
    };
    grants::effect_of(class, verb)
}

impl Engine {
    /// What `agent` holds for a call of `effect`: its grants, with write
    /// held only while its tree allows it (`fleet::writes`, #526).
    pub(super) fn held_for(&self, agent: AgentId, effect: Effect) -> grants::Grants {
        let mut held = self
            .agents
            .get(&agent)
            .map_or(super::NO_GRANTS, |state| state.grants);
        if effect == Effect::Write {
            held.write = self.may_write(agent);
        }
        held
    }
}
