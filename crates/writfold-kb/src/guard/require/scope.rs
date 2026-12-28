//! Whether a rule's `repos` take the repository a call is in, as the two
//! told facts `guard::applies` judges (#229): some entry without `!` names
//! it, and some `!` entry does. A subject outside any repository is told
//! "not included"; a repository that could not be located is a doubt on
//! both sides, which keeps the rule (`doubt_keeps_rule`). Agreement with
//! the earlier `scope::covers` reading is `repos_agree_with_covers` in
//! `proofs/Writfold/Scope.lean`.
use crate::gate::subject::Subject;
use crate::workspace::Workspace;
use std::path::Path;
use writfold_core::account::search;
use writfold_core::guard::{Fact, applies};
use writfold_core::scope::glob;

/// The `repos` word for the declared repositories (#248).
pub const DECLARED: &str = "@declared";

/// Whether a rule with these `repos` judges a call whose repository is
/// `subject` (`Err` when it could not be located). `declared` is whether
/// some remote of the subject is at a declared URL, when a rule asks.
pub(super) fn takes<E>(
    repos: &[String],
    subject: &Result<Option<Subject>, E>,
    declared: Option<Fact>,
) -> bool {
    let (included, excluded) = match (subject, repos.is_empty()) {
        (_, true) => (Fact::Met, Fact::Unmet),
        (Ok(Some(s)), false) => with_declared(repos, named(repos, &s.name), declared),
        (Ok(None), false) => (Fact::Unmet, Fact::Unmet),
        (Err(_), false) => (Fact::Unknown, Fact::Unknown),
    };
    applies(included, excluded)
}

/// What a rule's `repos` say of a repository, as three facts: `Met` it is
/// taken, `Unmet` it is left out, `Unknown` it could not be told (#754).
pub(crate) fn answer<E>(
    repos: &[String],
    subject: &Result<Option<Subject>, E>,
    declared: Option<Fact>,
) -> Fact {
    let (included, excluded) = match (subject, repos.is_empty()) {
        (_, true) => (Fact::Met, Fact::Unmet),
        (Ok(Some(s)), false) => with_declared(repos, named(repos, &s.name), declared),
        (Ok(None), false) => (Fact::Unmet, Fact::Unmet),
        (Err(_), false) => (Fact::Unknown, Fact::Unknown),
    };
    match (applies(included, excluded), included, excluded) {
        (false, _, _) => Fact::Unmet,
        (true, Fact::Met, Fact::Unmet) => Fact::Met,
        (true, _, _) => Fact::Unknown,
    }
}

/// What a rule's `repos` say of the repository at `dir`: the call's place,
/// read without Git or the index (#754).
pub(super) fn repos_fact(ws: &Workspace, repos: &[String], dir: &Path) -> Fact {
    if repos.is_empty() {
        return Fact::Met;
    }
    let subject = (|| -> Result<Option<Subject>, String> {
        let dir = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
        let Some(repo) = crate::workspace::find_repo(&dir).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let name = crate::stale::repos::mapped_name(Some(ws), &repo.work_tree)
            .or_else(|| crate::declared::clone_name(&ws.root, &repo.git_dir))
            .or_else(|| crate::stale::repos::main_name(&repo.git_dir))
            .or_else(|| {
                repo.work_tree
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "repo".into());
        Ok(Some(Subject {
            top: repo.work_tree,
            git_dir: repo.git_dir,
            name,
            kb_runs_prefix: None,
        }))
    })();
    let declared = match (&subject, asks_declared(repos)) {
        (Ok(Some(s)), true) => Some(declared_fact(&ws.root, s)),
        _ => None,
    };
    answer(repos, &subject, declared)
}

/// Whether some rule's `repos` names `@declared` or `!@declared`.
pub(super) fn asks_declared(repos: &[String]) -> bool {
    repos
        .iter()
        .any(|p| p.strip_prefix('!').unwrap_or(p) == DECLARED)
}

/// Some remote of the subject is at a declared URL: `account::search` over
/// its remotes, so remotes or declarations that did not read are a doubt,
/// never "not declared".
pub(super) fn declared_fact(root: &Path, subject: &Subject) -> Fact {
    let config =
        writfold_runtime::gitconfig::file(&crate::stale::repos::common_dir(&subject.git_dir));
    let (Ok(text), Ok(all)) = (crate::files::text(config), crate::declared::read(root)) else {
        return search(false, false);
    };
    let remotes: Vec<Option<String>> = crate::stale::target::remotes(&text)
        .into_iter()
        .filter_map(|(_, url)| url)
        .map(|u| writfold_records::repo_url::key(&u))
        .collect();
    let found = all.iter().any(|d| {
        d.urls()
            .map(writfold_records::repo_url::key)
            .any(|u| u.is_some() && remotes.contains(&u))
    });
    search(true, found)
}

/// Fold `@declared` into the two told facts: a name hit decides; else a
/// `@declared` entry carries the membership fact, doubt included.
fn with_declared(
    repos: &[String],
    (inc, exc): (Fact, Fact),
    declared: Option<Fact>,
) -> (Fact, Fact) {
    let member = declared.unwrap_or(Fact::Unknown);
    let or = |told: Fact, asked: bool| match (told, asked) {
        (Fact::Met, _) | (_, false) => told,
        (_, true) => member,
    };
    let inc_asked = repos.iter().any(|p| p == DECLARED);
    let exc_asked = repos.iter().any(|p| p.strip_prefix('!') == Some(DECLARED));
    (or(inc, inc_asked), or(exc, exc_asked))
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

/// Whether a stop rule judges this actor's stop (#709, `stopactor`):
/// without `agents` only the main agent's; with it, the actors named.
pub(crate) fn takes_stop(agents: &[String], actor_type: Option<&str>, main: bool) -> bool {
    let (included, excluded) = match actor_type {
        Some(t) if !agents.is_empty() => named(agents, t),
        _ => (Fact::Unknown, Fact::Unknown),
    };
    writfold_core::stopactor::stop_applies(!agents.is_empty(), main, included, excluded)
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
