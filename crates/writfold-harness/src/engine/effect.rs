//! What a call does, for the grants (#478).
use crate::tool::{Call, Kind};
use writfold_core::native::grants::{self, Class, Effect, Verb};

/// What a call does, for the grants: its kind's effect and, for `kb`, its
/// verb's (the host's reading of a verb line; the kernel's is `effect_of`).
pub(super) fn of(call: &Call) -> Effect {
    let class = match call.kind {
        Kind::Read => Class::Read,
        Kind::Write => Class::Write,
        Kind::Shell => Class::Shell,
        Kind::Kb => Class::Kb,
        Kind::Skill => Class::Skill,
        Kind::Spawn => Class::Spawn,
        Kind::Mail => Class::Mail,
        Kind::Deliver => Class::Deliver,
        Kind::Publish => Class::Publish,
    };
    let verb = match call.subject.split_whitespace().next() {
        Some("gate") => Verb::Gate,
        Some("plan" | "checkpoint") => Verb::Plan,
        _ => Verb::Read,
    };
    grants::effect_of(class, verb)
}
