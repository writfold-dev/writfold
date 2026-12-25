//! How far a KB branch is from its upstream, and whether one commit is in
//! another's history, from local refs only.
//!
//! One `for-each-ref` spawn: the branch's configured upstream and Git's own
//! ahead/behind count against the remote-tracking ref as last fetched.
//! One `merge-base --is-ancestor` spawn for ancestry. Nothing here fetches
//! or contacts a remote.
use super::kb::{KbRepository, read};
use super::{GitBudgets, GitError, GitExecutable};
use crate::process;
use std::sync::atomic::AtomicBool;
use writfold_domain::GitObjectId;

/// A branch's upstream and the commits each side has that the other lacks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbUpstream {
    /// The upstream's short name, such as `origin/main`.
    pub name: String,
    pub ahead: u64,
    pub behind: u64,
    /// The remote-tracking ref no longer exists.
    pub gone: bool,
}

/// The upstream of `branch` (a full ref name such as `refs/heads/main`),
/// or `None` when the branch is absent or has no upstream configured.
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
pub fn kb_upstream(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    branch: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<KbUpstream>, GitError> {
    if !branch.starts_with("refs/heads/") {
        return Err(GitError::Malformed("upstream of a non-branch ref"));
    }
    let args = [
        "for-each-ref",
        "--format=%(refname)%09%(upstream:short)%09%(upstream:track,nobracket)",
        branch,
    ];
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    let text = String::from_utf8(output).map_err(|_| GitError::Malformed("for-each-ref output"))?;
    Ok(text.lines().find_map(|line| parse(line, branch)))
}

/// Whether `ancestor` is `descendant` or in its history. Both must be
/// commits that exist (resolve them first): Git's exit 1 means "no", and
/// any other failure is an error.
pub fn kb_is_ancestor(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    ancestor: &GitObjectId,
    descendant: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<bool, GitError> {
    let args = [
        "merge-base",
        "--is-ancestor",
        ancestor.as_str(),
        descendant.as_str(),
    ];
    match read(executable, repository, &args, &[], budgets, cancelled) {
        Ok(_) => Ok(true),
        Err(GitError::Process(process::ProcessError::Command {
            status: Some(1), ..
        })) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether some ref reaches `commit` (a commit that exists; resolve it
/// first): one `for-each-ref --contains` spawn, stopping at the first ref.
/// A commit only the reflog or a dangling object holds is not reached.
pub fn kb_anchored(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    commit: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<bool, GitError> {
    let contains = format!("--contains={}", commit.as_str());
    let args = [
        "for-each-ref",
        "--count=1",
        "--format=%(refname)",
        contains.as_str(),
    ];
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    Ok(output.iter().any(|b| !b.is_ascii_whitespace()))
}

/// One `<ref>\t<upstream>\t<track>` line, if it is `branch`'s and names
/// an upstream.
fn parse(line: &str, branch: &str) -> Option<KbUpstream> {
    let mut parts = line.splitn(3, '\t');
    let (name, upstream, track) = (parts.next()?, parts.next()?, parts.next().unwrap_or(""));
    if name != branch || upstream.is_empty() {
        return None;
    }
    let count = |side: &str| {
        track
            .split(", ")
            .find_map(|part| part.strip_prefix(side)?.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };
    Some(KbUpstream {
        name: upstream.to_owned(),
        ahead: count("ahead "),
        behind: count("behind "),
        gone: track.trim() == "gone",
    })
}

#[cfg(test)]
mod tests {
    use super::{KbUpstream, parse};

    #[test]
    fn track_lines() {
        let at = |ahead, behind, gone| {
            Some(KbUpstream {
                name: "origin/main".into(),
                ahead,
                behind,
                gone,
            })
        };
        let main = "refs/heads/main";
        assert_eq!(
            parse("refs/heads/main\torigin/main\t", main),
            at(0, 0, false)
        );
        assert_eq!(
            parse("refs/heads/main\torigin/main\tbehind 4", main),
            at(0, 4, false)
        );
        assert_eq!(
            parse("refs/heads/main\torigin/main\tahead 1, behind 12", main),
            at(1, 12, false)
        );
        assert_eq!(
            parse("refs/heads/main\torigin/main\tgone", main),
            at(0, 0, true)
        );
        assert_eq!(parse("refs/heads/main\t\t", main), None);
        assert_eq!(parse("refs/heads/main/x\torigin/x\tbehind 1", main), None);
    }
}
