//! Post-command hashing of changed files (capped at 64 files / 16 MiB)
//! and view renewal through the proved `native::change::renew_observed`
//! (#1584, #1740).
use super::super::*;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};

/// Maximum changed files hashed per command result (#1740).
pub(in super::super) const OBSERVED_FILES_LIMIT: usize = 64;
/// Maximum total bytes hashed across changed files per command result (#1740).
pub(in super::super) const OBSERVED_BYTES_LIMIT: u64 = 16 * 1024 * 1024;

/// One observed changed file with its before/after digests (#1740).
#[derive(Clone, Debug)]
pub(in super::super) struct ChangedFile {
    pub path: PathBuf,
    pub before: Option<[u8; 32]>,
    pub after: Option<[u8; 32]>,
    pub absent_before: bool,
    pub absent_after: bool,
    pub digest_omitted: bool,
}

pub(super) struct HashBudget {
    files: usize,
    bytes: u64,
    pub omitted: bool,
}

impl HashBudget {
    pub(super) fn new() -> Self {
        Self {
            files: 0,
            bytes: 0,
            omitted: false,
        }
    }

    fn take(&mut self, len: u64) -> bool {
        if self.files < OBSERVED_FILES_LIMIT
            && self.bytes.saturating_add(len) <= OBSERVED_BYTES_LIMIT
        {
            self.files = self.files.saturating_add(1);
            self.bytes = self.bytes.saturating_add(len);
            true
        } else {
            self.omitted = true;
            false
        }
    }
}

fn entry_stat(entry: Option<&inventory::Entry>) -> Option<crate::seen::Stat> {
    let e = entry?;
    if e.dir || e.mode & 0o170_000 != 0o100_000 {
        return None;
    }
    Some((e.len, e.mtime_ns))
}

fn hash_and_verify(abs: &Path, expected: Option<crate::seen::Stat>) -> (Option<[u8; 32]>, bool) {
    let Ok(bytes) = std::fs::read(abs) else {
        return (None, false);
    };
    let dig: [u8; 32] = Sha256::digest(&bytes).into();
    let now_stat = crate::seen::stat_of(abs);
    let moved = expected.is_some() && now_stat != expected;
    if moved {
        (None, true)
    } else {
        (Some(dig), false)
    }
}

impl Run {
    fn before_digest_for(
        &self,
        agent: AgentId,
        abs: &Path,
        canon: &Path,
        before_entry: Option<&inventory::Entry>,
        before_stat: Option<crate::seen::Stat>,
    ) -> Option<[u8; 32]> {
        before_entry
            .and_then(|e| self.known.digests.before_digest(abs, e))
            .or_else(|| {
                let rec = self.seen.read(agent, canon)?;
                if rec.stat == before_stat {
                    rec.digest.try_into().ok()
                } else {
                    None
                }
            })
    }

    fn digest_one(
        &self,
        agent: AgentId,
        tree: &Path,
        (before, after): (&inventory::Inventory, &inventory::Inventory),
        rel: &Path,
        (renew, prefix_full): (bool, bool),
        budget: &mut HashBudget,
    ) -> ChangedFile {
        let abs = tree.join(rel);
        let canon = std::fs::canonicalize(&abs).unwrap_or_else(|_| abs.clone());
        let (before_entry, after_entry) = (before.entries.get(rel), after.entries.get(rel));
        let (before_stat, after_stat) = (entry_stat(before_entry), entry_stat(after_entry));
        let before_dig = self.before_digest_for(agent, &abs, &canon, before_entry, before_stat);
        let path = if prefix_full {
            abs.clone()
        } else {
            rel.to_path_buf()
        };
        let absent_before = before_entry.is_none();
        let Some((len, _)) = after_stat else {
            self.seen.moved(&canon);
            return ChangedFile {
                path,
                before: before_dig,
                after: None,
                absent_before,
                absent_after: after_entry.is_none(),
                digest_omitted: false,
            };
        };
        if !renew {
            self.seen.moved(&canon);
            return ChangedFile {
                path,
                before: before_dig,
                after: None,
                absent_before,
                absent_after: false,
                digest_omitted: false,
            };
        }
        if !budget.take(len) {
            self.seen.moved(&canon);
            return ChangedFile {
                path,
                before: None,
                after: None,
                absent_before,
                absent_after: false,
                digest_omitted: true,
            };
        }
        let (after_dig, moved) = hash_and_verify(&abs, after_stat);
        self.seen.renew_by_command(
            agent,
            &canon,
            before_stat,
            after_dig.map(|d| d.to_vec()),
            after_stat,
            moved,
        );
        ChangedFile {
            path,
            before: before_dig,
            after: after_dig,
            absent_before,
            absent_after: false,
            digest_omitted: false,
        }
    }

    /// Digest changed files within the 64-file / 16 MiB cap and renew
    /// `agent`'s views via the proved `native::change::renew_observed`
    /// (#1584, #1740).
    pub(super) fn digest_and_renew(
        &self,
        agent: AgentId,
        tree: &Path,
        both: (&inventory::Inventory, &inventory::Inventory),
        own: &[PathBuf],
        flags: (bool, bool),
        budget: &mut HashBudget,
    ) -> Vec<ChangedFile> {
        own.iter()
            .map(|rel| self.digest_one(agent, tree, both, rel, flags, budget))
            .collect()
    }
}
