//! Names under namespaces (#298). A declaration is known by its
//! qualified name: `service` in the root namespace, `infra/service` in
//! the namespace `infra` (a subdirectory; nesting joins with `/`). A
//! reference is qualified, which is exact, or short, which
//! [`writfold_core::vocab::scoped`] resolves from the counts of the
//! declarations in the reference's own namespace and in the root. A
//! record has no namespace: its short kind is looked up in the root
//! (owner question 1 of #320). Tested IO: the decision is the kernel's.
use writfold_core::vocab::{Scope, scoped};

/// `service` in `infra` is `infra/service`; in the root, `service`.
pub fn qualify(ns: &str, short: &str) -> String {
    match ns.is_empty() {
        true => short.to_owned(),
        false => format!("{ns}/{short}"),
    }
}

/// A qualified name as its namespace and its short name.
pub fn split(qualified: &str) -> (&str, &str) {
    qualified.rsplit_once('/').unwrap_or(("", qualified))
}

/// What a reference found among the known names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Found {
    /// The one declaration, as its position in the known names.
    One(usize),
    /// Two or more at the step that decided: never a choice.
    Many(Vec<usize>),
    Missing,
    /// The namespace the name is looked for in first was not listed: what
    /// it declares is not known, so the name is never the root's (#1731).
    Unlisted,
}

/// Whether a file of the namespace `ns` may be missing from the names: it,
/// or a namespace above it, is one of `unlisted`.
pub fn hidden(unlisted: &[String], ns: &str) -> bool {
    unlisted.iter().any(|u| {
        let below = ns.strip_prefix(u.as_str());
        u.is_empty() || below.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// Look `name` up among `known` (qualified names), written in namespace
/// `from`; `unlisted` are the namespaces that could not be listed. Every
/// reference to a declaration is resolved here.
pub fn find<'a>(
    known: impl IntoIterator<Item = &'a str>,
    unlisted: &[String],
    (from, name): (&str, &str),
) -> Found {
    let known: Vec<&str> = known.into_iter().collect();
    let at = |ns: &str, short: &str| -> Vec<usize> {
        let mut out = Vec::new();
        for (i, k) in known.iter().enumerate() {
            if split(k) == (ns, short) {
                out.push(i);
            }
        }
        out
    };
    let (first, own, root) = if name.contains('/') {
        let (ns, short) = split(name);
        (ns, at(ns, short), Vec::new())
    } else {
        (from, at(from, name), at("", name))
    };
    if own.is_empty() && hidden(unlisted, first) {
        return Found::Unlisted;
    }
    let (decided, one) = match scoped(own.len(), root.len()) {
        Scope::Own => (own, true),
        Scope::Root => (root, true),
        Scope::Ambiguous if own.len() > 1 => (own, false),
        Scope::Ambiguous => (root, false),
        Scope::Missing => return Found::Missing,
    };
    match decided.first() {
        Some(first) if one => Found::One(*first),
        _ => Found::Many(decided),
    }
}

/// The names to offer for a mistyped reference: the known qualified
/// names, and, for a short word, the qualified names whose short name
/// is near it.
pub fn near<'a>(written: &str, known: &[&'a str]) -> Vec<&'a str> {
    use writfold_sources::diag::suggest::suggest;
    let direct = suggest(written, known);
    if !direct.is_empty() || written.contains('/') {
        return direct;
    }
    let shorts: Vec<&str> = known.iter().map(|k| split(k).1).collect();
    let close = suggest(written, &shorts);
    known
        .iter()
        .filter(|k| close.contains(&split(k).1))
        .copied()
        .collect()
}

pub use crate::parse::vref::{is_namespace, is_qname};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_name_prefers_its_own_namespace_then_the_root() {
        let known = ["service", "infra/service", "infra/db", "other/web", "web"];
        assert_eq!(find(known, &[], ("infra", "service")), Found::One(1));
        assert_eq!(find(known, &[], ("", "service")), Found::One(0));
        assert_eq!(find(known, &[], ("infra", "web")), Found::One(4));
        assert_eq!(find(known, &[], ("infra", "other/web")), Found::One(3));
        assert_eq!(find(known, &[], ("other", "db")), Found::Missing);
        assert_eq!(find(known, &[], ("", "infra/db")), Found::One(2));
        assert_eq!(find(known, &[], ("", "nope/db")), Found::Missing);
    }

    #[test]
    fn an_unlisted_namespace_never_gives_way_to_the_root() {
        let known = ["service", "infra/db", "other/web"];
        let unlisted = ["infra".to_owned()];
        let of = |from, name| find(known, &unlisted, (from, name));
        assert_eq!(of("infra", "service"), Found::Unlisted);
        assert_eq!(of("infra/edge", "service"), Found::Unlisted);
        assert_eq!(of("", "infra/x"), Found::Unlisted);
        assert_eq!(of("infra", "db"), Found::One(1));
        assert_eq!(of("infrastructure", "service"), Found::One(0));
        assert_eq!(of("other", "nope"), Found::Missing);
        let all = [String::new()];
        assert_eq!(find(known, &all, ("other", "service")), Found::Unlisted);
        assert_eq!(find(known, &all, ("", "nope")), Found::Unlisted);
    }

    #[test]
    fn two_at_the_deciding_step_are_listed_never_chosen() {
        let twice = ["a/x", "a/x", "x"];
        assert_eq!(find(twice, &[], ("a", "x")), Found::Many(vec![0, 1]));
        let root = ["x", "x"];
        assert_eq!(find(root, &[], ("", "x")), Found::Many(vec![0, 1]));
        assert_eq!(find(root, &[], ("b", "x")), Found::Many(vec![0, 1]));
    }

    #[test]
    fn a_name_is_slugs_joined_with_slashes() {
        assert!(is_qname("a") && is_qname("infra/service") && is_qname("a/b/c"));
        assert!(!is_qname("") && !is_qname("/a") && !is_qname("a/") && !is_qname("A/b"));
    }

    #[test]
    fn a_typo_is_offered_qualified() {
        let known = ["infra/service", "root-thing"];
        assert_eq!(near("servce", &known), ["infra/service"]);
        assert_eq!(near("root-thin", &known), ["root-thing"]);
    }
}
