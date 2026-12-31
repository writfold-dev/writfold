//! Session-local preimage retention and `/undo` (#1739, #1737).
//!
//! Before every file change, preserves the file's preimage in
//! `<git-dir>/writfold/undo/<session>/`: tries `hard_link` first (zero copy on
//! the same filesystem), falling back to a copy capped at 64 MiB per session
//! (evicting oldest copies first). Never committed to Git; never travels with
//! a run.
mod apply;

use crate::seen::Seen;
use apply::{admit_undo_cell, apply_undo_cell, format_restored};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_harness::claim::Claimed;
use writfold_harness::id::AgentId;

/// Per-session copy cap for fallback preimage copies when `hard_link` fails (64 MiB).
pub const COPY_CAP_BYTES: u64 = 64 * 1024 * 1024;

/// Deterministic 64-bit digest projection for `CellWant::Digest(u64)`.
pub(crate) fn digest_u64(bytes: &[u8]) -> u64 {
    let mut buf = [0_u8; 8];
    let n = bytes.len().min(8);
    buf[..n].copy_from_slice(&bytes[..n]);
    u64::from_le_bytes(buf)
}

/// Preserved preimage of one file cell before a change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Preimage {
    /// File did not exist before the change.
    Absent,
    /// Zero-copy hard link to the original inode (0 bytes toward copy cap).
    HardLink { slot: PathBuf, digest: Vec<u8> },
    /// Fallback byte copy counted against the 64 MiB session cap.
    Copy {
        slot: PathBuf,
        bytes: u64,
        digest: Vec<u8>,
    },
    /// Copy preimage was evicted or exceeded the session copy cap.
    Dropped,
}

/// One written cell recorded in an undoable edit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UndoCell {
    pub path: String,
    pub canonical: PathBuf,
    pub preimage: Preimage,
    /// SHA-256 left by the edit, or `None` if the file was deleted/moved-from.
    pub after_digest: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
struct UndoEntry {
    call_id: u64,
    agent: AgentId,
    cells: Vec<UndoCell>,
    undone: bool,
}

#[derive(Debug)]
struct Inner {
    dir: Option<PathBuf>,
    copy_cap: u64,
    copied_bytes: u64,
    next_slot: u64,
    force_copy: bool,
    entries: Vec<UndoEntry>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            dir: None,
            copy_cap: COPY_CAP_BYTES,
            copied_bytes: 0,
            next_slot: 1,
            force_copy: false,
            entries: Vec::new(),
        }
    }
}

/// Shared session-local undo store (#1739).
#[derive(Clone, Debug, Default)]
pub struct UndoStore(Arc<Mutex<Inner>>);

impl UndoStore {
    /// Store preimages under `<git_dir>/writfold/undo/<session>/`.
    pub fn in_git_dir(git_dir: &Path, session: &str) -> Self {
        let clean: String = session
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        Self::with_cap(
            git_dir.join("writfold").join("undo").join(clean),
            COPY_CAP_BYTES,
        )
    }

    /// Store preimages in `dir` with an explicit copy cap (useful in tests).
    pub fn with_cap(dir: PathBuf, copy_cap: u64) -> Self {
        Self(Arc::new(Mutex::new(Inner {
            dir: Some(dir),
            copy_cap,
            ..Inner::default()
        })))
    }

    /// Force copy fallback (skipping `hard_link`) to exercise cap/eviction in tests.
    #[cfg(test)]
    pub(crate) fn with_cap_force_copy(dir: PathBuf, copy_cap: u64) -> Self {
        Self(Arc::new(Mutex::new(Inner {
            dir: Some(dir),
            copy_cap,
            force_copy: true,
            ..Inner::default()
        })))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Total copied bytes currently retained under the fallback copy cap.
    #[cfg(test)]
    pub(crate) fn copied_bytes(&self) -> u64 {
        self.lock().copied_bytes
    }

    /// Capture the preimage of an existing file BEFORE it is replaced or removed.
    pub fn capture_file(
        &self,
        claimed: &Claimed,
        call_id: u64,
        file: &Path,
        before_digest: Vec<u8>,
    ) -> Preimage {
        if claimed.of(writfold_harness::wants::Act::Write).is_err() {
            return Preimage::Dropped;
        }
        let mut inner = self.lock();
        let Some(dir) = inner.dir.clone() else {
            return Preimage::Dropped;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return Preimage::Dropped;
        }
        let seq = inner.next_slot;
        inner.next_slot = inner.next_slot.saturating_add(1);
        let slot = dir.join(format!("c{call_id}-{seq}.pre"));
        if !inner.force_copy && std::fs::hard_link(file, &slot).is_ok() {
            return Preimage::HardLink {
                slot,
                digest: before_digest,
            };
        }
        let Ok(bytes) = std::fs::read(file) else {
            return Preimage::Dropped;
        };
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if len > inner.copy_cap {
            return Preimage::Dropped;
        }
        evict_oldest_copies(claimed, &mut inner, len);
        if inner.copied_bytes.saturating_add(len) > inner.copy_cap {
            return Preimage::Dropped;
        }
        if std::fs::write(&slot, &bytes).is_err() {
            return Preimage::Dropped;
        }
        inner.copied_bytes = inner.copied_bytes.saturating_add(len);
        Preimage::Copy {
            slot,
            bytes: len,
            digest: before_digest,
        }
    }

    /// Record an edit's written cells (only the cells that actually landed).
    pub fn record_edit(&self, call_id: u64, agent: AgentId, cells: Vec<UndoCell>) {
        if cells.is_empty() {
            return;
        }
        self.lock().entries.push(UndoEntry {
            call_id,
            agent,
            cells,
            undone: false,
        });
    }

    /// Undo the last recorded change (or `target_call` if named), verified
    /// cell-by-cell through `native::change::cell::admit_cell` before writing.
    pub fn undo(
        &self,
        claimed: &Claimed,
        target_call: Option<u64>,
        only_agent: Option<AgentId>,
        seen: &Seen,
    ) -> Result<String, String> {
        claimed.of(writfold_harness::wants::Act::Write)?;
        let latest_edit_id = self
            .lock()
            .entries
            .iter()
            .rev()
            .find(|e| !e.undone && only_agent.is_none_or(|a| e.agent == a))
            .map(|e| e.call_id);
        if let Some((_, is_emit, summary)) = seen.non_undoable_for(target_call, latest_edit_id) {
            return if is_emit {
                Err(format!(
                    "refused: cannot undo emit `{summary}` (an emit leaves the machine and is never undone); nothing was changed"
                ))
            } else {
                Err(format!(
                    "refused: cannot undo command `{summary}` (`run` kept no preimage); nothing was changed"
                ))
            };
        }
        let (idx, entry) = self.pick_entry(target_call, only_agent)?;
        for cell in &entry.cells {
            if matches!(cell.preimage, Preimage::Dropped) {
                return Err(format!(
                    "refused: preimage for {} was dropped (exceeded 64 MiB session copy cap); nothing was changed",
                    cell.path
                ));
            }
        }
        for cell in &entry.cells {
            admit_undo_cell(cell)?;
        }
        let mut lines = Vec::with_capacity(entry.cells.len());
        for cell in &entry.cells {
            apply_undo_cell(claimed, cell, entry.agent, seen)?;
            lines.push(format_restored(cell));
        }
        let mut inner = self.lock();
        if let Some(slot) = inner.entries.get_mut(idx) {
            slot.undone = true;
        }
        let count = entry.cells.len();
        let noun = if count == 1 { "file" } else { "files" };
        Ok(format!(
            "undid call {} ({count} {noun} restored)\n{}",
            entry.call_id,
            lines.join("\n")
        ))
    }

    fn pick_entry(
        &self,
        target_call: Option<u64>,
        only_agent: Option<AgentId>,
    ) -> Result<(usize, UndoEntry), String> {
        let inner = self.lock();
        let found = match target_call {
            Some(id) => inner.entries.iter().enumerate().rev().find(|(_, e)| {
                e.call_id == id && !e.undone && only_agent.is_none_or(|a| e.agent == a)
            }),
            None => inner
                .entries
                .iter()
                .enumerate()
                .rev()
                .find(|(_, e)| !e.undone && only_agent.is_none_or(|a| e.agent == a)),
        };
        match found {
            Some((idx, entry)) => Ok((idx, entry.clone())),
            None => match target_call {
                Some(id) => Err(format!(
                    "refused: no undoable change for call {id} in this session; nothing was changed"
                )),
                None => Err("nothing to undo in this session".to_owned()),
            },
        }
    }
}

fn evict_oldest_copies(claimed: &Claimed, inner: &mut Inner, needed: u64) {
    if claimed.of(writfold_harness::wants::Act::Write).is_err() {
        return;
    }
    for entry in &mut inner.entries {
        if inner.copied_bytes.saturating_add(needed) <= inner.copy_cap {
            break;
        }
        for cell in &mut entry.cells {
            if inner.copied_bytes.saturating_add(needed) <= inner.copy_cap {
                break;
            }
            if let Preimage::Copy { slot, bytes, .. } = &cell.preimage {
                let sz = *bytes;
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best-effort cleanup of evicted preimage copy"
                )]
                let _ = std::fs::remove_file(slot);
                inner.copied_bytes = inner.copied_bytes.saturating_sub(sz);
                cell.preimage = Preimage::Dropped;
            }
        }
    }
}
