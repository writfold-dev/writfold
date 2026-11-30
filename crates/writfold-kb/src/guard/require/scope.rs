//! Whether a rule's `repos` take the repository a call is in, as the two
//! told facts `guard::applies` judges (#229): some entry without `!` names
//! it, and some `!` entry does. A subject outside any repository is told
//! "not included"; a repository that could not be located is a doubt on
//! both sides, which keeps the rule (`doubt_keeps_rule`). Agreement with
//! the earlier `scope::covers` reading is `repos_agree_with_covers` in
//! `proofs/Writfold/Scope.lean`.
use crate::gate::subject::Subject;
use writfold_core::guard::{Fact, applies};
use writfold_core::scope::glob;

/// Whether a rule with these `repos` judges a call whose repository is
/// `subject` (`Err` when it could not be located).
pub(super) fn takes<E>(repos: &[String], subject: &Result<Option<Subject>, E>) -> bool {
    let (included, excluded) = match (subject, repos.is_empty()) {
        (_, true) => (Fact::Met, Fact::Unmet),
        (Ok(Some(s)), false) => named(repos, &s.name),
        (Ok(None), false) => (Fact::Unmet, Fact::Unmet),
        (Err(_), false) => (Fact::Unknown, Fact::Unknown),
    };
    applies(included, excluded)
}

/// Whether a rule with these `agents` judges a call by an actor of this
/// type (`None`: a subagent whose type the harness did not tell, a doubt
/// on both sides, which keeps the rule).
pub(super) fn takes_actor(agents: &[String], actor_type: Option<&str>) -> bool {
    let (included, excluded) = match (actor_type, agents.is_empty()) {
        (_, true) => (Fact::Met, Fact::Unmet),
        (Some(t), false) => named(agents, t),
        (None, false) => (Fact::Unknown, Fact::Unknown),
    };
    applies(included, excluded)
}

/// The two told facts for a name (a repository's, an actor type).
fn named(repos: &[String], name: &str) -> (Fact, Fact) {
    let hit = |exclude: bool| {
        repos.iter().any(|p| match p.strip_prefix('!') {
            Some(rest) => exclude && glob(rest, name),
            None => !exclude && glob(p, name),
        })
    };
    let told = |b: bool| if b { Fact::Met } else { Fact::Unmet };
    (told(hit(false)), told(hit(true)))
}

#[cfg(test)]
mod tests {
    use super::{named, takes_actor};
    use writfold_core::guard::applies;
    use writfold_core::scope::in_scope;

    #[test]
    fn agents_judge_the_actor_type_and_doubt_keeps_the_rule() {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(takes_actor(&[], None));
        assert!(takes_actor(&v(&["*", "!reviewer"]), Some("main")));
        assert!(!takes_actor(&v(&["*", "!reviewer"]), Some("reviewer")));
        assert!(!takes_actor(&v(&["main"]), Some("worker")));
        assert!(takes_actor(&v(&["main"]), None));
    }

    #[test]
    fn repos_decide_as_covers_does() {
        let lists: [&[&str]; 5] = [
            &["*"],
            &["writfold"],
            &["*", "!scratch-*"],
            &["!scratch-*", "*"],
            &["!writfold"],
        ];
        for list in lists {
            let repos: Vec<String> = list.iter().map(|s| s.to_string()).collect();
            for name in ["writfold", "scratch-gist", "other"] {
                let (i, e) = named(&repos, name);
                assert_eq!(applies(i, e), in_scope(list, name), "{list:?} {name}");
            }
        }
    }
}
