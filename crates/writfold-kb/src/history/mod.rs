//! Links from history (#31, RFC 2026-11-20-links-from-trailers-and-at-commit):
//! the tracker items a record's commits name in their trailers, and the
//! commits that name a tracker item.
//!
//! The walk behind a record is a universe (law U, `Calculus.History`):
//! each commit read is judged; a shallow clone's missing history, the
//! history past the walk's limit and each counted trailer that named
//! nothing readable are left over. "Found" holds over any walk; "none"
//! only over a whole one ([`writfold_core::account::search`] over
//! [`writfold_core::account::whole`], proved). Nothing found here is
//! written to the index or read by the vocabulary: a derived edge is never
//! a live link (`Calculus.History.derived_never_a_record`).
//!
//! The `git log` walk, the shallow check and the trailer reading are
//! tested, not proved.
use crate::error::Result;
use crate::session::Session;
use crate::workspace::{CANCELLED, GitTool, Repo, budgets};
use writfold_core::account::{Member, member, search, whole};
use writfold_core::guard::Fact;
use writfold_runtime::git::{KbMessage, KbWalk, kb_history};

pub(crate) mod decision_source;
pub mod links;
pub mod trailers;

/// One reference a commit names under a counted trailer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Found {
    pub reference: String,
    pub key: String,
    pub commit: String,
    pub subject: String,
    /// The KB-relative paths the commit touched.
    pub paths: Vec<String>,
}

/// What a walk found and what it says: found, none, or unknown with why.
#[derive(Clone, Debug)]
pub struct Walked {
    pub found: Vec<Found>,
    pub fact: Fact,
    /// Why the walk was not whole, when it was not.
    pub why: Vec<String>,
}

impl Walked {
    fn unknown(why: String) -> Self {
        Self {
            found: Vec::new(),
            fact: Fact::Unknown,
            why: vec![why],
        }
    }

    /// The trailer word: `found`, `none` or `unknown`.
    pub fn word(&self) -> &'static str {
        match self.fact {
            Fact::Met => "found",
            Fact::Unmet => "none",
            Fact::Unknown => "unknown",
        }
    }
}

/// The most commits a walk reads: `$WRITFOLD_KB_HISTORY`, default 1000.
pub fn limit() -> usize {
    std::env::var("WRITFOLD_KB_HISTORY")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n: &usize| *n > 0)
        .unwrap_or(1000)
}

/// The repository and commit history is read from: an `--at` answer's
/// commit, else `HEAD` of the KB's repository.
fn source(session: &Session<'_>) -> Option<(Repo, String)> {
    if let Some(origin) = &session.origin {
        return Some(origin.clone());
    }
    session.pin.head.as_ref()?;
    Some((session.ws.repo.clone()?, "HEAD".to_owned()))
}

fn log(session: &Session<'_>, repo: &Repo, walk: KbWalk<'_>) -> Result<Vec<KbMessage>> {
    Ok(match &session.git {
        Some(git) => kb_history(git, repo.reads(), walk, budgets()?, &CANCELLED)?,
        None => {
            let tool = GitTool::locate()?;
            let git = tool.admit()?;
            kb_history(&git, repo.reads(), walk, budgets()?, &CANCELLED)?
        }
    })
}

/// Walk `pathspec` (KB-relative; `None` for the whole KB root) and keep
/// the references `keep` accepts.
fn walk(
    session: &Session<'_>,
    pathspec: Option<&str>,
    keep: impl Fn(&str) -> bool,
) -> Result<Walked> {
    let vocabulary = match links::read(&session.ws.root) {
        Ok(v) => v,
        Err(why) => return Ok(Walked::unknown(why)),
    };
    let Some((repo, from)) = source(session) else {
        return Ok(Walked::unknown(
            "the KB is not under Git: it has no history".into(),
        ));
    };
    let spec = match pathspec {
        Some(path) => format!("{}{path}", repo.prefix),
        None => repo.pathspec().to_owned(),
    };
    let most = limit();
    let walk = KbWalk {
        from: &from,
        pathspec: &spec,
        follow: pathspec.is_some(),
        limit: most.saturating_add(1),
    };
    let mut messages = log(session, &repo, walk)?;
    let cut = messages.len() > most;
    messages.truncate(most);
    let shallow = crate::stale::repos::shallow(&repo.git_dir);
    let mut members: Vec<Member> = vec![member(true, false, false); messages.len()];
    let mut found = Vec::new();
    let mut unread = 0;
    for message in messages {
        let said = trailers::read(&vocabulary, &message.message);
        unread += said.unread;
        let subject = message.message.lines().next().unwrap_or("").to_owned();
        let paths: Vec<String> = (message.paths.iter())
            .filter_map(|p| p.strip_prefix(repo.prefix.as_str()).map(str::to_owned))
            .collect();
        for named in said.named.into_iter().filter(|n| keep(&n.reference)) {
            found.push(Found {
                reference: named.reference,
                key: named.key,
                commit: message.id.clone(),
                subject: subject.clone(),
                paths: paths.clone(),
            });
        }
    }
    let left = usize::from(shallow) + usize::from(cut) + unread;
    members.extend(std::iter::repeat_n(member(false, false, false), left));
    let fact = search(whole(&members), !found.is_empty());
    let mut why = Vec::new();
    if shallow {
        why.push("a shallow clone: history stops at its boundary".to_owned());
    }
    if cut {
        why.push(format!(
            "the walk stopped at {most} commits (WRITFOLD_KB_HISTORY)"
        ));
    }
    if unread > 0 {
        why.push(format!(
            "{unread} counted trailer(s) named nothing readable"
        ));
    }
    Ok(Walked { found, fact, why })
}

/// The tracker items named by the commits behind the file at `path`.
pub fn behind(session: &Session<'_>, path: &str) -> Result<Walked> {
    walk(session, Some(path), |_| true)
}

/// The commits of the KB root's history that name `reference`.
pub fn naming(session: &Session<'_>, reference: &str) -> Result<Walked> {
    walk(session, None, |r| r == reference)
}

/// `text` as a tracker reference in the KB's forms, or `None`.
pub fn reference(session: &Session<'_>, text: &str) -> Option<String> {
    let vocabulary = links::read(&session.ws.root).ok()?;
    let normal = trailers::normal(text);
    vocabulary.is_reference(&normal).then_some(normal)
}
