//! What this session has read and written, per file (#455, #535): the
//! facts the proved `native::splice::batch::apply_all` is given. A read
//! counts once its result was recorded at the post-tool site; until then
//! it is pending. It licenses the bytes it returned (one flag a byte,
//! unioned over reads of the same bytes): a partial read licenses only its
//! lines. Every write this session makes moves the file's write
//! generation, so a read from before it can never be replayed, even onto
//! restored bytes; the bytes this session wrote are known to it.
//! Tested-only bookkeeping: the decision is the kernel's.
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use writfold_harness::id::{AgentId, CallId};

/// The SHA-256 of a file's bytes.
pub fn digest(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// One read that returned: the file and its digest, the file's size, and
/// the bytes the read returned.
#[derive(Debug)]
struct Returned {
    agent: AgentId,
    file: PathBuf,
    digest: Vec<u8>,
    size: usize,
    bytes: std::ops::Range<usize>,
}

/// What a session knows of one file at a digest and write generation: the
/// flags (`1` returned to the session) the kernel is given.
#[derive(Clone, Debug)]
pub struct Known {
    pub digest: Vec<u8>,
    pub generation: u64,
    pub flags: Vec<u8>,
}

#[derive(Debug, Default)]
struct State {
    /// Reads that returned and are not recorded yet.
    pending: BTreeMap<CallId, Returned>,
    /// What each agent's recorded reads and its own writes cover, per
    /// file: a sibling's read never licenses another agent's edit (#526).
    read: BTreeMap<(AgentId, PathBuf), Known>,
    /// How many writes this session made to each file.
    generation: BTreeMap<PathBuf, u64>,
    /// Shell calls in flight and what each one changed (#748).
    shell: BTreeMap<CallId, Shell>,
}

/// A shell call's ledger length at admission and, once it ended, the files
/// the harness attributed to it (`None`: it could not attribute them).
#[derive(Debug, Default)]
struct Shell {
    from: u64,
    ended: Option<Option<Vec<PathBuf>>>,
}

/// Shared by the `read` and `edit` tools and the post-tool site.
#[derive(Clone, Debug, Default)]
pub struct Seen(Rc<RefCell<State>>);

impl Seen {
    /// A read of `file` (of `size` bytes, at `digest`) returned `bytes` for `call`.
    pub fn returned(
        &self,
        call: CallId,
        agent: AgentId,
        file: &Path,
        digest: Vec<u8>,
        size: usize,
        bytes: std::ops::Range<usize>,
    ) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            let file = file.to_path_buf();
            state.pending.insert(
                call,
                Returned {
                    agent,
                    file,
                    digest,
                    size,
                    bytes,
                },
            );
        }
    }

    /// `call`'s result was recorded: if it was a read, the session has seen
    /// those bytes of the file at that digest and its present generation. A
    /// read of the same bytes adds to what was seen; a read of other bytes
    /// replaces it.
    pub fn recorded(&self, call: CallId) {
        let Ok(mut state) = self.0.try_borrow_mut() else {
            return;
        };
        let Some(read) = state.pending.remove(&call) else {
            return;
        };
        let generation = state.generation.get(&read.file).copied().unwrap_or(0);
        let key = (read.agent, read.file.clone());
        let same = state
            .read
            .get(&key)
            .is_some_and(|known| known.digest == read.digest && known.generation == generation);
        let mut flags = match state.read.get(&key) {
            Some(known) if same => known.flags.clone(),
            _ => vec![0; read.size],
        };
        if let Some(span) = flags.get_mut(read.bytes) {
            span.fill(1);
        }
        state.read.insert(
            key,
            Known {
                digest: read.digest,
                generation,
                flags,
            },
        );
    }

    /// A shell `call` was admitted with the ledger `from` bytes long: a
    /// write an edit tool made since then was judged at its own call.
    pub fn shell_admitted(&self, call: CallId, from: u64) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.shell.insert(call, Shell { from, ended: None });
        }
    }

    /// The shell `call` ended, and the harness attributed `files` to it
    /// (`None`: it could not).
    pub fn shell_ended(&self, call: CallId, files: Option<Vec<PathBuf>>) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.shell.entry(call).or_default().ended = Some(files);
        }
    }

    /// The shell `call` changed `changed` (relative to `tree`); `exact` when
    /// the harness is sure these are all its own changes, else `None`.
    pub fn shell_changed(&self, call: CallId, (tree, changed): (&Path, &[PathBuf]), exact: bool) {
        self.shell_ended(
            call,
            exact.then(|| changed.iter().map(|p| tree.join(p)).collect()),
        );
    }

    /// What a shell `call` was admitted at and attributed, once it ended;
    /// asked once, by the post-tool site.
    pub fn shell_taken(&self, call: CallId) -> Option<(u64, Option<Vec<PathBuf>>)> {
        let mut state = self.0.try_borrow_mut().ok()?;
        let done = state.shell.remove(&call)?;
        Some((done.from, done.ended?))
    }

    /// The context was cut (#457): no read is credit any more, since the
    /// model no longer has the bytes. Generations stay: what changed stays
    /// changed.
    pub fn forget(&self) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.read.clear();
            state.pending.clear();
        }
    }

    /// What the last recorded read of `file`, and this session's writes
    /// since, cover.
    pub fn read(&self, agent: AgentId, file: &Path) -> Option<Known> {
        self.0
            .try_borrow()
            .ok()?
            .read
            .get(&(agent, file.to_path_buf()))
            .cloned()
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
    /// the result: what it had seen, with its own change applied (`flags`
    /// are the kernel's, or every byte for a file it created).
    pub fn wrote(&self, agent: AgentId, file: &Path, digest: Vec<u8>, flags: Vec<u8>) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            let next = state
                .generation
                .get(file)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
            state.read.insert(
                (agent, file.to_path_buf()),
                Known {
                    digest,
                    generation: next,
                    flags,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_counts_once_recorded_a_partial_read_adds_up_and_a_write_moves_the_generation() {
        let seen = Seen::default();
        let file = Path::new("/w/a.rs");
        seen.returned(CallId(1), AgentId(0), file, digest(b"a\nb\nc\n"), 6, 0..2);
        assert!(seen.read(AgentId(0), file).is_none());
        seen.recorded(CallId(1));
        let known = seen
            .read(AgentId(0), file)
            .map(|k| (k.digest, k.generation, k.flags));
        assert_eq!(
            known,
            Some((digest(b"a\nb\nc\n"), 0, vec![1, 1, 0, 0, 0, 0]))
        );
        // Another part of the same bytes adds to it.
        seen.returned(CallId(2), AgentId(0), file, digest(b"a\nb\nc\n"), 6, 4..6);
        seen.recorded(CallId(2));
        assert_eq!(
            seen.read(AgentId(0), file).map(|k| k.flags),
            Some(vec![1, 1, 0, 0, 1, 1])
        );
        // A read of other bytes replaces what was seen.
        seen.returned(CallId(3), AgentId(0), file, digest(b"x\n"), 2, 0..1);
        seen.recorded(CallId(3));
        assert_eq!(
            seen.read(AgentId(0), file).map(|k| k.flags),
            Some(vec![1, 0])
        );
        seen.wrote(AgentId(0), file, digest(b"b"), vec![1]);
        assert_eq!(seen.generation(file), 1);
        assert_eq!(
            seen.read(AgentId(0), file)
                .map(|k| (k.digest, k.generation)),
            Some((digest(b"b"), 1))
        );
        // A read recorded twice does not come back.
        seen.recorded(CallId(1));
        assert_eq!(seen.read(AgentId(0), file).map(|k| k.generation), Some(1));
    }

    #[test]
    fn a_siblings_read_never_licenses_another_agents_edit() {
        let seen = Seen::default();
        let file = Path::new("/w/a.rs");
        seen.returned(CallId(1), AgentId(1), file, digest(b"a\n"), 2, 0..2);
        seen.recorded(CallId(1));
        assert!(seen.read(AgentId(1), file).is_some());
        assert!(seen.read(AgentId(2), file).is_none());
        // A write by the other agent moves the file's generation for both.
        seen.wrote(AgentId(2), file, digest(b"b\n"), vec![1, 1]);
        assert_eq!(seen.read(AgentId(1), file).map(|k| k.generation), Some(0));
        assert_eq!(seen.generation(file), 1);
    }
}
