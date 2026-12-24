//! Whether the repository at a folder can be trusted by what it holds, for
//! a session that ran before there was a record of what was there.
use super::super::profile::check_config;
use super::discover;
use std::io::Read as _;
use std::path::Path;
use writfold_domain::GitObjectFormat;

/// The most of a configuration that is read; a longer one is not inert.
const LIMIT: u64 = 1 << 20;

/// Whether the `.git` at `root` stays read-only under the sandbox and its
/// configuration holds only the inert keys of [`check_config`]: no include,
/// no program, no worktree's own configuration.
pub(super) fn repository(root: &Path) -> bool {
    let Some(found) = discover(root).filter(|found| found.work_tree.as_deref() == Some(root))
    else {
        return false;
    };
    let dot = root.join(".git");
    let shared = found.git_dir.join("commondir");
    // A directory of its own, or a linked worktree as Git makes one.
    let held = match std::fs::symlink_metadata(&dot) {
        Ok(meta) if meta.is_dir() => !shared.exists(),
        _ => !crate::contain::gitdir::outside(root).is_empty(),
    };
    let common = std::fs::read_to_string(&shared).map_or_else(
        |_| found.git_dir.clone(),
        |named| found.git_dir.join(named.trim()),
    );
    let own = std::fs::symlink_metadata(found.git_dir.join("config.worktree"));
    held && own.is_err() && plain(&common.join("config"))
}

fn plain(config: &Path) -> bool {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(config).and_then(|file| file.take(LIMIT).read_to_end(&mut bytes));
    let whole = read.is_ok_and(|length| u64::try_from(length).is_ok_and(|n| n < LIMIT));
    whole
        && [GitObjectFormat::Sha1, GitObjectFormat::Sha256]
            .into_iter()
            .any(|format| check_config(&bytes, format).is_ok())
}
