//! What a call does, for the grants (#478).
use super::Engine;
use crate::{
    id::AgentId,
    tool::{Call, Kind},
};
use writfold_core::native::grants::{self, Class, Effect, Verb};

/// What a call does, for the grants: its kind's effect and, for `kb`, its
/// verb's (the host's reading of a verb line; the kernel's is `effect_of`).
pub(crate) fn of(call: &Call) -> Effect {
    // A web fetch is a network effect, held only by an agent whose profile
    // lists it (#677); the host's reading, the grants' kernel is `allows`.
    if call.kind == Kind::Web {
        return Effect::Network;
    }
    let class = match call.kind {
        Kind::Read => Class::Read,
        Kind::Write => Class::Write,
        Kind::Shell => Class::Shell,
        Kind::Kb => Class::Kb,
        Kind::Skill => Class::Skill,
        Kind::Spawn => Class::Spawn,
        Kind::Mail => Class::Mail,
        Kind::Ask => Class::Ask,
        Kind::Deliver => Class::Deliver,
        Kind::Publish => Class::Publish,
        Kind::Web => Class::Ask,
    };
    let verb = match call.subject.split_whitespace().next() {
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
