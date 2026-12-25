use super::GitError;
use std::path::Path;

/// Refuse a repository a contained command could have made ([`super::host`]).
pub(super) fn allowed(git_dir: &Path, work_tree: Option<&Path>) -> Result<(), GitError> {
    match super::host::allows(git_dir, work_tree) {
        true => Ok(()),
        false => Err(GitError::UnsupportedProfile(super::host::MADE_SINCE)),
    }
}
