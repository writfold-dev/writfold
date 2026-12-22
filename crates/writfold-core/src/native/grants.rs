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
//! - `call_within_grants` (`within`): a call whose effect the agent does not
//!   hold is denied whatever its site said, and never passes on any other
//!   ground; with `dispatch_needs_pass`, every dispatched effect was held.
//! - `one_plan_writer` (`lend`, `give_back`): the plan effect is lent, never
//!   copied: a child holds it only if its spawn asked for it and its parent
//!   held it, and then its parent does not; it returns once, at the child's
//!   end. So at most one live agent of a line of descent holds it.
//! - `kb_is_three_effects` (`effect_of`): a `kb` call's effect is its verb's:
//!   reading verbs, `gate run`, or `plan`/`checkpoint`, three different
//!   effects, so a read-only child cannot advance the plan.
use crate::guard::Decision;

/// One kind of effect a call can have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Read,
    Write,
    Shell,
    Network,
    /// The reading verbs of `kb`.
    Kb,
    /// `kb gate run`.
    Gate,
    /// `kb plan` and `kb checkpoint`: the one writer of the run's plan.
    Plan,
    Skill,
    Spawn,
    Mail,
    Deliver,
    Publish,
    /// Having the host make a commit (#852).
    Commit,
    /// Asking the operator a question (`ask`, #552).
    Ask,
}

/// The effects an agent holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Grants {
    pub read: bool,
    pub write: bool,
    pub shell: bool,
    pub network: bool,
    pub kb: bool,
    pub gate: bool,
    pub plan: bool,
    pub skill: bool,
    pub spawn: bool,
    pub mail: bool,
    pub deliver: bool,
    pub publish: bool,
    pub commit: bool,
    pub ask: bool,
}

/// Whether `g` allows `effect`.
pub fn allows(g: Grants, effect: Effect) -> bool {
    match effect {
        Effect::Read => g.read,
        Effect::Write => g.write,
        Effect::Shell => g.shell,
        Effect::Network => g.network,
        Effect::Kb => g.kb,
        Effect::Gate => g.gate,
        Effect::Plan => g.plan,
        Effect::Skill => g.skill,
        Effect::Spawn => g.spawn,
        Effect::Mail => g.mail,
        Effect::Deliver => g.deliver,
        Effect::Publish => g.publish,
        Effect::Commit => g.commit,
        Effect::Ask => g.ask,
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
        gate: asked.gate && parent.gate,
        plan: asked.plan && parent.plan,
        skill: asked.skill && parent.skill,
        spawn: asked.spawn && parent.spawn,
        mail: asked.mail && parent.mail,
        deliver: asked.deliver && parent.deliver,
        publish: asked.publish && parent.publish,
        commit: asked.commit && parent.commit,
        ask: asked.ask && parent.ask,
    }
}

/// A child's grants, or `None` when the parent may not spawn.
pub fn child(parent: Grants, asked: Grants) -> Option<Grants> {
    if !parent.spawn {
        return None;
    }
    Some(meet(asked, parent))
}

/// What a child may ask the operator for (#552): the meet of what its
/// spawn asked and what its parent may ask, or `None` when the parent may
/// not spawn. The same meet as the grants', over a second set, so a
/// descendant at any depth may ask for nothing an ancestor may not.
pub fn askable_child(parent: Grants, parent_askable: Grants, asked: Grants) -> Option<Grants> {
    if parent.spawn {
        Some(meet(asked, parent_askable))
    } else {
        None
    }
}

/// A site's `ask` decision about a call, bounded by what its agent may ask
/// the operator for: a request for an effect outside `askable` is denied,
/// so no box is raised for it.
pub fn request_within(site: Decision, askable: Grants, effect: Effect) -> Decision {
    within(site, askable, effect)
}

/// A child's grants, and what its parent keeps while the child lives, or
/// `None` when the parent may not spawn. The plan effect is lent: when the
/// child holds it, the parent does not.
pub fn lend(parent: Grants, asked: Grants) -> Option<(Grants, Grants)> {
    if parent.spawn {
        let kid = meet(asked, parent);
        let kept = if kid.plan {
            Grants {
                plan: false,
                ..parent
            }
        } else {
            parent
        };
        Some((kept, kid))
    } else {
        None
    }
}

/// What a parent holds again once a child ended: the plan effect returns
/// if the child held it.
pub fn give_back(kept: Grants, kid: Grants) -> Grants {
    Grants {
        plan: kept.plan || kid.plan,
        ..kept
    }
}

/// A site's decision about a call, bounded by the agent's grants: an effect
/// the agent does not hold is denied whatever the site said.
pub fn within(site: Decision, held: Grants, effect: Effect) -> Decision {
    if allows(held, effect) {
        site
    } else {
        Decision::Deny
    }
}

/// The kind of a call, as the grants see it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Read,
    Write,
    Shell,
    Kb,
    Skill,
    Spawn,
    Mail,
    Deliver,
    Publish,
    Commit,
    Ask,
}

/// What a `kb` call does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verb {
    /// A reading verb.
    Read,
    /// `gate run`.
    Gate,
    /// `plan` or `checkpoint`.
    Plan,
}

/// The effect of a call: its kind's, and for `kb` its verb's.
pub fn effect_of(class: Class, verb: Verb) -> Effect {
    match class {
        Class::Read => Effect::Read,
        Class::Write => Effect::Write,
        Class::Shell => Effect::Shell,
        Class::Kb => match verb {
            Verb::Read => Effect::Kb,
            Verb::Gate => Effect::Gate,
            Verb::Plan => Effect::Plan,
        },
        Class::Skill => Effect::Skill,
        Class::Spawn => Effect::Spawn,
        Class::Mail => Effect::Mail,
        Class::Deliver => Effect::Deliver,
        Class::Publish => Effect::Publish,
        Class::Commit => Effect::Commit,
        Class::Ask => Effect::Ask,
    }
}

#[cfg(test)]
mod tests;
