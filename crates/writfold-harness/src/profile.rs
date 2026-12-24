//! What a declared agent profile says a child asks for (#531). The host
//! reads the project's profiles and tells the engine once, before the
//! session starts (`Event::Profiles`, journaled, so a resumed session
//! spawns the same children). A profile only asks: the child's grants are
//! `native::grants::lend(parent, asks)`, so it holds nothing its parent
//! does not (`profile_only_asks`).
use writfold_core::native::grants::Grants;

/// The rows a child starts with, as (source, text), shared by every child
/// of one profile.
pub type Rows = std::sync::Arc<[(String, String)]>;

/// One declared profile, as a spawn sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub id: String,
    /// The effects it asks for.
    pub asks: Grants,
    /// Its request budget, when the profile names one.
    pub fuel: Option<u64>,
    /// It asks for a tree of its own.
    pub own: bool,
    /// The model and the effort it asks to run on (#975). The operator's
    /// list decides.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// What its child may ask the operator for (#552); `None` leaves it to
    /// the spawn's own list. Met with the parent's own set, and narrowed
    /// further, never widened, by the spawn.
    pub askable: Option<Grants>,
    /// What the child's context starts with: the profile's instructions
    /// and each of its skills', as (source, text) rows.
    /// Shared, not copied: every child of the profile starts from the very
    /// same bytes (#532), so a provider's prompt cache can serve them all.
    pub rows: Rows,
}

type Pick = (&'static str, fn(&Grants) -> bool, fn(&mut Grants));

const EFFECTS: [Pick; 14] = [
    ("read", |g| g.read, |g| g.read = true),
    ("write", |g| g.write, |g| g.write = true),
    ("shell", |g| g.shell, |g| g.shell = true),
    ("network", |g| g.network, |g| g.network = true),
    ("kb", |g| g.kb, |g| g.kb = true),
    ("gate", |g| g.gate, |g| g.gate = true),
    ("plan", |g| g.plan, |g| g.plan = true),
    ("skill", |g| g.skill, |g| g.skill = true),
    ("spawn", |g| g.spawn, |g| g.spawn = true),
    ("mail", |g| g.mail, |g| g.mail = true),
    ("deliver", |g| g.deliver, |g| g.deliver = true),
    ("publish", |g| g.publish, |g| g.publish = true),
    ("commit", |g| g.commit, |g| g.commit = true),
    ("ask", |g| g.ask, |g| g.ask = true),
];

/// The names of the effects `g` holds, in a fixed order.
pub fn effect_names(g: Grants) -> Vec<&'static str> {
    (EFFECTS.iter())
        .filter(|(_, held, _)| held(&g))
        .map(|(name, ..)| *name)
        .collect()
}

/// The grants naming exactly these effects, or `None` for a name that is
/// not an effect.
pub fn grants_named<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Grants> {
    let mut g = Grants {
        read: false,
        write: false,
        shell: false,
        network: false,
        kb: false,
        gate: false,
        plan: false,
        skill: false,
        spawn: false,
        mail: false,
        deliver: false,
        publish: false,
        commit: false,
        ask: false,
    };
    for name in names {
        let (_, _, set) = EFFECTS.iter().find(|(known, ..)| *known == name)?;
        set(&mut g);
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_grants_are_each_others_inverse() {
        let all = grants_named(EFFECTS.iter().map(|(name, ..)| *name));
        assert_eq!(all.map(effect_names).map(|n| n.len()), Some(14));
        let some = grants_named(["read", "shell"]);
        assert_eq!(some.map(effect_names), Some(vec!["read", "shell"]));
        assert_eq!(grants_named(["read", "fly"]), None);
        assert_eq!(grants_named([]).map(effect_names), Some(vec![]));
    }
}
