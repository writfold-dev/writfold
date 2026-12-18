//! What an agent may do, and what a subagent inherits (#478,
//! `proofs/Calculus/Grants.lean`). A child's grants are the meet of what
//! its spawn asked for and what its parent holds, so a child can never do
//! what its parent could not, at any depth. Which grants a session starts
//! with and how a call's effect is classified are the host's (tested).
//!
//! Laws (each a theorem in `Calculus.Grants`, linked by `meet_implements`,
//! `allows_implements` and `child_implements`):
//! - `meet_exact`: the meet allows an effect exactly when both sides do.
//! - `grants_narrow`: whatever a child is allowed, its parent is allowed.
//! - `never_more_than_asked`: whatever a child is allowed, it asked for.
//! - `narrow_trans`: a descendant at any depth is allowed only what every
//!   ancestor is allowed.
//! - `spawn_needs_spawn`: only a parent allowed to spawn has a child.

/// One kind of effect a call can have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Read,
    Write,
    Shell,
    Network,
    Kb,
    Skill,
    Spawn,
    Mail,
    Deliver,
    Publish,
}

/// The effects an agent holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Grants {
    pub read: bool,
    pub write: bool,
    pub shell: bool,
    pub network: bool,
    pub kb: bool,
    pub skill: bool,
    pub spawn: bool,
    pub mail: bool,
    pub deliver: bool,
    pub publish: bool,
}

/// Whether `g` allows `effect`.
pub fn allows(g: Grants, effect: Effect) -> bool {
    match effect {
        Effect::Read => g.read,
        Effect::Write => g.write,
        Effect::Shell => g.shell,
        Effect::Network => g.network,
        Effect::Kb => g.kb,
        Effect::Skill => g.skill,
        Effect::Spawn => g.spawn,
        Effect::Mail => g.mail,
        Effect::Deliver => g.deliver,
        Effect::Publish => g.publish,
    }
}

/// What both allow.
pub fn meet(asked: Grants, parent: Grants) -> Grants {
    Grants {
        read: asked.read && parent.read,
        write: asked.write && parent.write,
        shell: asked.shell && parent.shell,
        network: asked.network && parent.network,
        kb: asked.kb && parent.kb,
        skill: asked.skill && parent.skill,
        spawn: asked.spawn && parent.spawn,
        mail: asked.mail && parent.mail,
        deliver: asked.deliver && parent.deliver,
        publish: asked.publish && parent.publish,
    }
}

/// A child's grants, or `None` when the parent may not spawn.
pub fn child(parent: Grants, asked: Grants) -> Option<Grants> {
    if !parent.spawn {
        return None;
    }
    Some(meet(asked, parent))
}

#[cfg(test)]
mod tests;
