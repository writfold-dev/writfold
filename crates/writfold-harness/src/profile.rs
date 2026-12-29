//! What a declared agent profile says a child asks for (#531). The host
//! reads the project's profiles and tells the engine once, before the
//! session starts (`Event::Profiles`, journaled, so a resumed session
//! spawns the same children). A profile only asks: the child's statements
//! are its parent's plus `authority::attenuate` (#1353), and `Act::Plan`
//! is lent by `native::grants::lend`, so it holds nothing its parent does
//! not.
use writfold_core::native::authority::Act;

/// The rows a child starts with, as (source, text), shared by every child
/// of one profile.
pub type Rows = std::sync::Arc<[(String, String)]>;

/// One declared profile, as a spawn sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub id: String,
    /// The acts it asks for.
    pub asks: Vec<Act>,
    /// Its request budget, when the profile names one.
    pub fuel: Option<u64>,
    /// It asks for a tree of its own.
    pub own: bool,
    /// The model and the effort it asks to run on (#975). The operator's
    /// list decides.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// What its child may ask the operator for (#552), by act; `None`
    /// leaves it to the spawn's own list. Narrowed by the parent's own set,
    /// and narrowed further, never widened, by the spawn.
    pub askable: Option<Vec<Act>>,
    /// What the child's context starts with: the profile's instructions
    /// and each of its skills', as (source, text) rows.
    /// Shared, not copied: every child of the profile starts from the very
    /// same bytes (#532), so a provider's prompt cache can serve them all.
    pub rows: Rows,
}

/// Every grantable act, in fixed order.
pub const ALL_ACTS: [Act; 17] = [
    Act::Read,
    Act::Report,
    Act::Write,
    Act::Run,
    Act::Reach,
    Act::Fetch,
    Act::Commit,
    Act::Publish,
    Act::Push,
    Act::Deliver,
    Act::Gate,
    Act::Plan,
    Act::Kb,
    Act::Skill,
    Act::Spawn,
    Act::Mail,
    Act::Ask,
];

/// What every named right maps to in `authority::Act`, in fixed order.
const NAMED: [(&str, &[Act]); 14] = [
    ("read", &[Act::Read, Act::Report]),
    ("write", &[Act::Write]),
    ("shell", &[Act::Run]),
    ("network", &[Act::Reach, Act::Fetch]),
    ("kb", &[Act::Kb]),
    ("gate", &[Act::Gate]),
    ("plan", &[Act::Plan]),
    ("skill", &[Act::Skill]),
    ("spawn", &[Act::Spawn]),
    ("mail", &[Act::Mail]),
    ("deliver", &[Act::Deliver]),
    ("publish", &[Act::Publish, Act::Push]),
    ("commit", &[Act::Commit]),
    ("ask", &[Act::Ask]),
];

/// Every grantable act.
pub fn all_acts() -> Vec<Act> {
    ALL_ACTS.to_vec()
}

/// What a plain spawn asks for when no profile names another set: everything
/// except `Plan` (which stays with the root, `one_plan_writer`) and `Commit`
/// (which only a profile can ask for, #852).
pub fn child_asks() -> Vec<Act> {
    ALL_ACTS
        .into_iter()
        .filter(|act| !matches!(act, Act::Plan | Act::Commit))
        .collect()
}

/// The acts in both `a` and `b`, in canonical order.
pub fn meet_acts(a: &[Act], b: &[Act]) -> Vec<Act> {
    ALL_ACTS
        .into_iter()
        .filter(|act| a.contains(act) && b.contains(act))
        .collect()
}

/// The acts missing from `held`, in canonical order.
pub fn lacks_from(held: &[Act]) -> Vec<Act> {
    ALL_ACTS
        .into_iter()
        .filter(|act| !held.contains(act))
        .collect()
}

/// The names of the effects `acts` holds, in a fixed order.
pub fn effect_names(acts: &[Act]) -> Vec<&'static str> {
    NAMED
        .iter()
        .filter(|(_, list)| list.first().is_some_and(|act| acts.contains(act)))
        .map(|(name, _)| *name)
        .collect()
}

/// The acts naming exactly these effects, or `None` for a name that is not
/// an effect.
pub fn acts_named<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Vec<Act>> {
    let mut acts = Vec::new();
    for name in names {
        let (_, list) = NAMED.iter().find(|(known, _)| *known == name)?;
        for act in *list {
            if !acts.contains(act) {
                acts.push(*act);
            }
        }
    }
    Some(
        ALL_ACTS
            .into_iter()
            .filter(|act| acts.contains(act))
            .collect(),
    )
}

/// The spawn `askable` name and prose words for `act`.
pub fn act_label(act: Act) -> (&'static str, &'static str) {
    match act {
        Act::Read | Act::Report => ("read", "read"),
        Act::Write => ("write", "write"),
        Act::Run => ("shell", "shell"),
        Act::Reach | Act::Fetch => ("network", "the network"),
        Act::Kb => ("kb", "kb"),
        Act::Gate => ("gate", "gates"),
        Act::Plan => ("plan", "the plan"),
        Act::Skill => ("skill", "skill"),
        Act::Spawn => ("spawn", "spawn"),
        Act::Mail => ("mail", "mail"),
        Act::Deliver => ("deliver", "deliver"),
        Act::Publish | Act::Push => ("publish", "publish"),
        Act::Commit => ("commit", "commit"),
        Act::Ask => ("ask", "ask"),
        Act::Send => ("send", "send"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_acts_are_each_others_inverse() {
        let all = acts_named(NAMED.iter().map(|(name, _)| *name));
        assert_eq!(all.as_deref().map(effect_names).map(|n| n.len()), Some(14));
        let some = acts_named(["read", "shell"]);
        assert_eq!(
            some.as_deref().map(effect_names),
            Some(vec!["read", "shell"])
        );
        assert_eq!(acts_named(["read", "fly"]), None);
        assert_eq!(acts_named([]).as_deref().map(effect_names), Some(vec![]));
    }
}
