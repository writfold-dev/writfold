//! What this session has read and written, per file (#455): the facts the
//! proved `native::splice::apply` is given. A read counts once its result
//! was recorded at the post-tool site; until then it is pending. Every
//! write this session makes moves the file's write generation, so a read
//! from before it can never be replayed, even onto restored bytes.
//! Tested-only bookkeeping: the decision is the kernel's.
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use writfold_harness::id::CallId;

/// The SHA-256 of a file's bytes.
pub fn digest(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

#[derive(Debug, Default)]
struct State {
    /// Reads that returned and are not recorded yet: the file and its digest.
    pending: BTreeMap<CallId, (PathBuf, Vec<u8>)>,
    /// The digest and generation of each file's last recorded read.
    read: BTreeMap<PathBuf, (Vec<u8>, u64)>,
    /// How many writes this session made to each file.
    generation: BTreeMap<PathBuf, u64>,
}

/// Shared by the `read` and `edit` tools and the post-tool site.
#[derive(Clone, Debug, Default)]
pub struct Seen(Rc<RefCell<State>>);

impl Seen {
    /// A read of `file` at `digest` returned for `call`.
    pub fn returned(&self, call: CallId, file: &Path, digest: Vec<u8>) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.pending.insert(call, (file.to_path_buf(), digest));
        }
    }

    /// `call`'s result was recorded: if it was a read, the session has seen
    /// the file at that digest and its present generation.
    pub fn recorded(&self, call: CallId) {
        if let Ok(mut state) = self.0.try_borrow_mut()
            && let Some((file, digest)) = state.pending.remove(&call)
        {
            let generation = state.generation.get(&file).copied().unwrap_or(0);
            state.read.insert(file, (digest, generation));
        }
    }

    /// The digest and generation of the last recorded read of `file`.
    pub fn read(&self, file: &Path) -> Option<(Vec<u8>, u64)> {
        self.0.try_borrow().ok()?.read.get(file).cloned()
    }

    /// The present write generation of `file`.
    pub fn generation(&self, file: &Path) -> u64 {
        (self.0.try_borrow().ok())
            .and_then(|state| state.generation.get(file).copied())
            .unwrap_or(0)
    }

    /// How many writes this session has made or seen made, in all: a
    /// number that moves whenever any file's generation does.
    pub fn writes(&self) -> u64 {
        (self.0.try_borrow().ok()).map_or(0, |state| state.generation.values().sum())
    }

    /// Something other than `edit` changed `file` (a command, #456): its
    /// generation moves and no read of it is current any more.
    pub fn moved(&self, file: &Path) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            let next = state
                .generation
                .get(file)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
        }
    }

    /// This session wrote `file`, leaving it at `digest`. The model knows
    /// the result: what it had seen, with its own change applied.
    pub fn wrote(&self, file: &Path, digest: Vec<u8>) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            let next = state
                .generation
                .get(file)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
            state.read.insert(file.to_path_buf(), (digest, next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_counts_once_recorded_and_a_write_moves_the_generation() {
        let seen = Seen::default();
        let file = Path::new("/w/a.rs");
        seen.returned(CallId(1), file, digest(b"a"));
        assert_eq!(seen.read(file), None);
        seen.recorded(CallId(1));
        assert_eq!(seen.read(file), Some((digest(b"a"), 0)));
        seen.wrote(file, digest(b"b"));
        assert_eq!(seen.generation(file), 1);
        assert_eq!(seen.read(file), Some((digest(b"b"), 1)));
        // A read recorded twice does not come back.
        seen.recorded(CallId(1));
        assert_eq!(seen.read(file), Some((digest(b"b"), 1)));
    }
}
