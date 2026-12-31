//! What each agent has seen of each file (#455, #535, #1584, #1736, #1740):
//! the per-agent view (`None`, `Lost`, or `Had`) handed to the proved
//! `native::splice::batch::apply_all` and `native::change::{admit,
//! renew_observed}`. Tested-only bookkeeping: the decisions are the
//! kernels'.
mod command;

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_core::native::change::Held;
use writfold_core::native::splice::View;
use writfold_harness::id::{AgentId, CallId};

/// The SHA-256 of a file's bytes.
pub fn digest(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// File length and nanosecond mtime used to compare against a command's
/// before/after inventory (#1584).
pub type Stat = (u64, i128);

/// Read `(len, mtime_ns)` for a regular file, if available.
pub fn stat_of(path: &Path) -> Option<Stat> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ns = i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
    Some((meta.len(), mtime_ns))
}

/// Why an agent's view of a file is lost (#1584, #1598).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LostWhy {
    Resumed,
    Rewound,
    Unreadable,
    Withheld,
}

impl LostWhy {
    /// Exact refusal message for a lost view (#1584, #1598).
    pub fn refusal(self, path: &str) -> String {
        let why = match self {
            LostWhy::Resumed => {
                format!(
                    "this session was closed and opened again, and what you had of {path} is not known"
                )
            }
            LostWhy::Rewound => {
                format!(
                    "the conversation was taken back, and what you have of {path} may be older than the file"
                )
            }
            LostWhy::Unreadable => format!("the session's record of {path} cannot be read"),
            LostWhy::Withheld => {
                format!(
                    "the read of {path} was withheld after the provider refused the request, so you did not see it"
                )
            }
        };
        format!("refused: {why}; nothing was changed; next: read {path}")
    }
}

/// One read that returned and awaits post-tool recording.
#[derive(Debug)]
struct Returned {
    agent: AgentId,
    file: PathBuf,
    digest: Vec<u8>,
    size: usize,
    bytes: Range<usize>,
    stat: Option<Stat>,
}

/// What an agent holds of one file when its view is `Had`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub digest: Vec<u8>,
    pub generation: u64,
    /// True when the agent read the whole file or wrote/created it whole.
    pub whole: bool,
    /// True when the agent's own `read` or `edit` gave the view; false if
    /// only a command's observed change gave it (#1584).
    pub own_look: bool,
    /// `(len, mtime_ns)` when the view was taken, for command before-check.
    pub stat: Option<Stat>,
    covered: Vec<Range<usize>>,
}

/// The three-valued view of one file for one agent (#1584).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AgentView {
    None,
    Lost(LostWhy),
    Had(Record),
}

impl AgentView {
    /// Convert to the splice kernel's `View`.
    pub fn to_splice_view(&self) -> View<'_> {
        match self {
            AgentView::None => View::None,
            AgentView::Lost(_) => View::Lost,
            AgentView::Had(rec) => View::Had {
                digest: rec.digest.as_slice(),
                generation: rec.generation,
            },
        }
    }

    /// Convert to the change kernel's `Held`.
    pub fn to_change_held(&self) -> Held {
        match self {
            AgentView::None => Held::None,
            AgentView::Lost(_) => Held::Lost,
            AgentView::Had(rec) if rec.whole => Held::Whole(rec.generation),
            AgentView::Had(rec) => Held::Named(rec.generation),
        }
    }

    /// True when an edit is this agent's first look at the file: it has no
    /// view or holds one only by a command's word. A lost view asks nothing
    /// more because it is refused before searching the file (#1584).
    pub fn needs_first_look(&self) -> bool {
        match self {
            AgentView::None => true,
            AgentView::Lost(_) => false,
            AgentView::Had(rec) => !rec.own_look,
        }
    }
}

#[derive(Clone, Debug)]
enum Entry {
    Had(Record),
    Lost(LostWhy),
    Cleared,
}

#[derive(Debug, Default)]
struct State {
    pending: BTreeMap<CallId, Returned>,
    /// File path read by each `read` / `@` call, so withholding that call
    /// revokes the agent's edit view (#1598).
    read_paths: BTreeMap<CallId, (AgentId, PathBuf)>,
    views: BTreeMap<(AgentId, PathBuf), Entry>,
    /// Agents whose every untouched view is lost (after resume or rewind).
    lost_all: BTreeMap<AgentId, LostWhy>,
    generation: BTreeMap<PathBuf, u64>,
    shell: BTreeMap<CallId, Shell>,
    /// Per-file write calls (`(call_id, agent)`) since the last commit seal (#1405).
    write_calls: BTreeMap<PathBuf, Vec<(u64, AgentId)>>,
    /// Non-undoable mutating calls (`run` commands and `push`/`publish` emits) (#1739).
    non_undoable: Vec<(u64, bool, String)>,
    /// Optional journal handle for multi-file change open/close lines (#1736).
    journal: Option<crate::journal::log::Log>,
}

#[derive(Debug, Default)]
struct Shell {
    from: u64,
    ended: Option<Option<Vec<PathBuf>>>,
}

/// Merge `added` into sorted disjoint `ranges` and report whether `0..size`
/// is wholly covered.
fn add_span(ranges: &mut Vec<Range<usize>>, added: Range<usize>, size: usize) -> bool {
    if size == 0 || (added.start == 0 && added.end >= size) {
        ranges.clear();
        return true;
    }
    if added.start < added.end {
        ranges.push(added);
        ranges.sort_by_key(|r| (r.start, r.end));
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
        for span in ranges.drain(..) {
            if let Some(last) = merged.last_mut()
                && span.start <= last.end
            {
                last.end = last.end.max(span.end);
            } else {
                merged.push(span);
            }
        }
        *ranges = merged;
    }
    ranges.len() == 1 && ranges[0].start == 0 && ranges[0].end >= size
}

/// Shared by `read`, `edit`, `run`, `adopt` and the policy sites.
#[derive(Clone, Debug, Default)]
pub struct Seen(Arc<Mutex<State>>);

impl Seen {
    /// A read of `file` (of `size` bytes, at `digest`) returned `bytes` for `call`.
    pub fn returned(
        &self,
        call: CallId,
        agent: AgentId,
        file: &Path,
        digest: Vec<u8>,
        size: usize,
        bytes: Range<usize>,
    ) {
        let stat = stat_of(file);
        if let Ok(mut state) = self.0.lock() {
            state.read_paths.insert(call, (agent, file.to_path_buf()));
            state.pending.insert(
                call,
                Returned {
                    agent,
                    file: file.to_path_buf(),
                    digest,
                    size,
                    bytes,
                    stat,
                },
            );
        }
    }

    /// `call`'s result was recorded: a read gives the agent a `Had` view of
    /// `file` at that digest and present generation, with `own_look = true`.
    pub fn recorded(&self, call: CallId) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let Some(read) = state.pending.remove(&call) else {
            return;
        };
        let generation = state.generation.get(&read.file).copied().unwrap_or(0);
        let key = (read.agent, read.file.clone());
        let (mut whole, mut covered) = match state.views.get(&key) {
            Some(Entry::Had(prev))
                if prev.digest == read.digest && prev.generation == generation =>
            {
                (prev.whole, prev.covered.clone())
            }
            _ => (false, Vec::new()),
        };
        if !whole {
            whole = add_span(&mut covered, read.bytes, read.size);
        }
        state.views.insert(
            key,
            Entry::Had(Record {
                digest: read.digest,
                generation,
                whole,
                own_look: true,
                stat: read.stat,
                covered,
            }),
        );
    }

    /// Look up `agent`'s three-valued view of `file`. Anything unsure (such
    /// as a poisoned lock) is `Lost(LostWhy::Unreadable)`, never `None`.
    pub fn view(&self, agent: AgentId, file: &Path) -> AgentView {
        let Ok(state) = self.0.lock() else {
            return AgentView::Lost(LostWhy::Unreadable);
        };
        match state.views.get(&(agent, file.to_path_buf())) {
            Some(Entry::Had(rec)) => AgentView::Had(rec.clone()),
            Some(Entry::Lost(why)) => AgentView::Lost(*why),
            Some(Entry::Cleared) => AgentView::None,
            None => match state.lost_all.get(&agent) {
                Some(why) => AgentView::Lost(*why),
                None => AgentView::None,
            },
        }
    }

    /// Compatibility accessor returning `Some` only for a held view.
    pub fn read(&self, agent: AgentId, file: &Path) -> Option<Record> {
        match self.view(agent, file) {
            AgentView::Had(rec) => Some(rec),
            AgentView::None | AgentView::Lost(_) => None,
        }
    }

    /// Whether an edit of `file` by `agent` is a first look (#1584).
    pub fn needs_first_look(&self, agent: AgentId, file: &Path) -> bool {
        self.view(agent, file).needs_first_look()
    }

    /// A `read` (or `@` attachment) result was withheld after a provider refusal
    /// (#1598): the model never saw its text, so mark the file's edit view as
    /// `Lost(LostWhy::Withheld)` via the proved `read_witness_valid` kernel.
    pub fn withheld(&self, agent: AgentId, call: CallId) {
        if writfold_core::native::withhold::read_witness_valid(true) {
            return;
        }
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let target = state
            .pending
            .remove(&call)
            .map(|r| (r.agent, r.file))
            .or_else(|| state.read_paths.get(&call).cloned());
        if let Some((who, file)) = target
            && who == agent
        {
            state
                .views
                .insert((who, file), Entry::Lost(LostWhy::Withheld));
        }
    }

    /// A session resumed: every agent that existed before the resume has a
    /// `Lost(Resumed)` view of every file, untouched ones included (#1584).
    pub fn resumed(&self, agents: &[AgentId]) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        state.views.clear();
        state.pending.clear();
        state.read_paths.clear();
        state.lost_all.insert(AgentId::MAIN, LostWhy::Resumed);
        for &agent in agents {
            state.lost_all.insert(agent, LostWhy::Resumed);
        }
    }

    /// `agent`'s conversation was rewound: every view of `agent` is
    /// `Lost(Rewound)`, untouched files included (#1584).
    pub fn rewound(&self, agent: AgentId) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        state.views.retain(|(who, _), _| *who != agent);
        state.pending.retain(|_, read| read.agent != agent);
        state.read_paths.retain(|_, (who, _)| *who != agent);
        state.lost_all.insert(agent, LostWhy::Rewound);
    }

    /// The present write generation of `file`.
    pub fn generation(&self, file: &Path) -> u64 {
        (self.0.lock().ok())
            .and_then(|state| state.generation.get(file).copied())
            .unwrap_or(0)
    }

    /// Total writes observed across the session.
    pub fn writes(&self) -> u64 {
        (self.0.lock().ok()).map_or(0, |state| state.generation.values().sum())
    }

    /// Something other than `agent`'s `edit` moved `file`: bump its
    /// generation so every existing view of it becomes stale.
    pub fn moved(&self, file: &Path) {
        if let Ok(mut state) = self.0.lock() {
            let next = state
                .generation
                .get(file)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
        }
    }

    /// `agent` wrote or created the whole file at `digest` (#1584, #1736).
    pub fn wrote_whole(&self, agent: AgentId, file: &Path, digest: Vec<u8>) {
        self.wrote_inner(agent, file, digest, true);
    }

    /// `agent` applied a splice to `file`, leaving `digest`: preserves
    /// `whole` iff the agent already held a current whole view (#1584, #1736).
    pub fn wrote_splice(&self, agent: AgentId, file: &Path, digest: Vec<u8>) {
        self.wrote_inner(agent, file, digest, false);
    }

    fn wrote_inner(&self, agent: AgentId, file: &Path, digest: Vec<u8>, force_whole: bool) {
        let stat = stat_of(file);
        if let Ok(mut state) = self.0.lock() {
            let prev_gen = state.generation.get(file).copied().unwrap_or(0);
            let keep_whole = force_whole
                || matches!(
                    state.views.get(&(agent, file.to_path_buf())),
                    Some(Entry::Had(rec)) if rec.whole && rec.generation == prev_gen
                );
            let next = prev_gen.saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
            state.views.insert(
                (agent, file.to_path_buf()),
                Entry::Had(Record {
                    digest,
                    generation: next,
                    whole: keep_whole,
                    own_look: true,
                    stat,
                    covered: Vec::new(),
                }),
            );
        }
    }

    /// `agent` deleted `file`: bumps generation and clears `agent`'s view.
    pub fn deleted(&self, agent: AgentId, file: &Path) {
        if let Ok(mut state) = self.0.lock() {
            let next = state
                .generation
                .get(file)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            state.generation.insert(file.to_path_buf(), next);
            state
                .views
                .insert((agent, file.to_path_buf()), Entry::Cleared);
        }
    }

    /// Record that `call` by `agent` wrote `file` for commit-seal provenance (#1405).
    pub fn record_write_call(&self, agent: AgentId, call: CallId, file: &Path) {
        let key = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        if let Ok(mut state) = self.0.lock() {
            let list = state.write_calls.entry(key).or_default();
            let entry = (call.0, agent);
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }

    /// Session write calls attributed to `file` since the last commit seal (#1405).
    pub fn write_calls_for(&self, file: &Path) -> Vec<(u64, AgentId)> {
        let key = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        self.0
            .lock()
            .ok()
            .and_then(|state| state.write_calls.get(&key).cloned())
            .unwrap_or_default()
    }

    /// Clear recorded write calls for `files` after sealing a commit (#1405).
    pub fn clear_write_calls(&self, files: &[PathBuf]) {
        if let Ok(mut state) = self.0.lock() {
            for file in files {
                let key = std::fs::canonicalize(file).unwrap_or_else(|_| file.clone());
                state.write_calls.remove(&key);
            }
        }
    }

    /// Record a non-undoable command (`is_emit = false`) or emit (`is_emit = true`) (#1739).
    pub fn record_non_undoable(&self, call_id: u64, is_emit: bool, summary: String) {
        if let Ok(mut state) = self.0.lock() {
            state.non_undoable.push((call_id, is_emit, summary));
        }
    }

    /// Find a non-undoable call matching `call_id` (if `Some`), or the latest one
    /// whose call id is strictly greater than `after_call` (if `None`).
    pub fn non_undoable_for(
        &self,
        target_call: Option<u64>,
        after_call: Option<u64>,
    ) -> Option<(u64, bool, String)> {
        let state = self.0.lock().ok()?;
        match target_call {
            Some(id) => state
                .non_undoable
                .iter()
                .rev()
                .find(|(cid, _, _)| *cid == id)
                .cloned(),
            None => state
                .non_undoable
                .last()
                .filter(|(cid, _, _)| after_call.is_none_or(|e| *cid > e))
                .cloned(),
        }
    }
}

#[cfg(test)]
mod tests;
