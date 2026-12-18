//! A rule's `kinds` key (#476, `Calculus.kind_scope_keeps_doubt`): one
//! rule file serves every host, scoped by the kind of effect instead of a
//! host's tool names. A host's binding reports the kind of each call, or
//! reports none; a rule is left out only on a told answer, so a host that
//! cannot say keeps the rule ([`crate::guard::applies`]).
use crate::guard::{Fact, applies};

/// A kind of effect, in a rule file's words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Read,
    Write,
    Shell,
    Skill,
    Spawn,
    Tool,
}

/// A stable code per kind, so two kinds compare as numbers.
pub fn code(kind: Kind) -> u8 {
    match kind {
        Kind::Read => 0,
        Kind::Write => 1,
        Kind::Shell => 2,
        Kind::Skill => 3,
        Kind::Spawn => 4,
        Kind::Tool => 5,
    }
}

/// Whether the reported kind is listed: unknown when the host reported
/// none.
pub fn kind_fact(listed: &[Kind], reported: Option<Kind>) -> Fact {
    let Some(kind) = reported else {
        return Fact::Unknown;
    };
    let wanted = code(kind);
    let mut index = 0;
    while index < listed.len() {
        if code(listed[index]) == wanted {
            return Fact::Met;
        }
        index += 1;
    }
    Fact::Unmet
}

/// Whether a rule judges a call: a rule without a `kinds` key (`scoped`
/// false) judges what it judged; with one, it is left out only when the
/// host told a kind that is not listed.
pub fn in_kind_scope(scoped: bool, listed: &[Kind], reported: Option<Kind>) -> bool {
    if !scoped {
        return applies(Fact::Met, Fact::Unmet);
    }
    applies(kind_fact(listed, reported), Fact::Unmet)
}

#[cfg(test)]
mod tests {
    use super::{Kind, in_kind_scope, kind_fact};
    use crate::guard::Fact;

    const KINDS: [Kind; 6] = [
        Kind::Read,
        Kind::Write,
        Kind::Shell,
        Kind::Skill,
        Kind::Spawn,
        Kind::Tool,
    ];

    #[test]
    fn a_host_that_cannot_say_keeps_the_rule() {
        for mask in 0u32..64 {
            let listed: alloc::vec::Vec<Kind> = KINDS
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, k)| *k)
                .collect();
            assert!(in_kind_scope(true, &listed, None));
            assert_eq!(kind_fact(&listed, None), Fact::Unknown);
            for k in KINDS {
                assert!(in_kind_scope(false, &listed, Some(k)));
                assert_eq!(in_kind_scope(true, &listed, Some(k)), listed.contains(&k));
            }
        }
    }
}
