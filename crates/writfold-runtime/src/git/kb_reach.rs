//! Questions about many commits in one walk (#1212). Commit ids go on
//! standard input, not the command line.
use super::kb::{KbRepository, read};
use super::{GitBudgets, GitError, GitExecutable};
use std::sync::atomic::AtomicBool;
use writfold_domain::GitObjectId;

fn lines(ids: &[GitObjectId]) -> Vec<u8> {
    let mut input = Vec::new();
    for id in ids {
        input.extend_from_slice(id.as_str().as_bytes());
        input.push(b'\n');
    }
    input
}

/// The commits that `commits` have and `without` lacks, each with its
/// parents: `rev-list --parents`. A commit of `commits` that is not listed is
/// `without` itself or an ancestor of it.
pub fn kb_beyond(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    commits: &[GitObjectId],
    without: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<(String, Vec<String>)>, GitError> {
    let mut input = lines(commits);
    input.push(b'^');
    input.extend_from_slice(without.as_str().as_bytes());
    input.push(b'\n');
    let args = ["rev-list", "--parents", "--stdin"];
    let output = read(executable, repository, &args, &input, budgets, cancelled)?;
    Ok(String::from_utf8_lossy(&output)
        .lines()
        .filter_map(|line| {
            let mut ids = line.split(' ').map(str::to_owned);
            Some((ids.next()?, ids.collect()))
        })
        .collect())
}

/// The commits reachable from `commits` that no ref under `refs/` reaches.
/// A commit of `commits` that is not listed is reached by a ref.
pub fn kb_unreached(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    commits: &[GitObjectId],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let args = ["rev-list", "--stdin", "--not", "--glob=refs/*"];
    let input = lines(commits);
    let output = read(executable, repository, &args, &input, budgets, cancelled)?;
    Ok(String::from_utf8_lossy(&output)
        .lines()
        .map(str::to_owned)
        .collect())
}
