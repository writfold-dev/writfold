//! Session-scoped proposed-change store (`change:N`) for `compose` -> `merge` (#1865).
//!
//! Pure data and in-memory registry (no imports from `crate::tools` or
//! `crate::seen`, respecting `boundaries.toml`). Dropped when the session ends.
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_harness::event::{PlannedProposal, PlannedProposalFile};
use writfold_harness::id::AgentId;

/// Maximum files one `compose` proposal may touch.
pub const MAX_PROPOSAL_FILES: usize = 200;
/// Maximum combined in-memory bytes held by one `compose` proposal (16 MiB).
pub const MAX_PROPOSAL_BYTES: usize = 16 * 1024 * 1024;
/// Maximum file rows shown inline in the `compose` result before summarizing.
const MAX_INLINE_FILES: usize = 5;

/// One planned file operation kept in memory until `merge {"from": "change:N"}`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProposedOp {
    Splice {
        before_digest: Vec<u8>,
        after_bytes: Vec<u8>,
        after_digest: Vec<u8>,
        places: usize,
        diff_lines: Vec<String>,
    },
    Create {
        after_bytes: Vec<u8>,
        after_digest: Vec<u8>,
        diff_lines: Vec<String>,
    },
    WriteOver {
        before_digest: Vec<u8>,
        after_bytes: Vec<u8>,
        after_digest: Vec<u8>,
        diff_lines: Vec<String>,
    },
    WriteNew {
        after_bytes: Vec<u8>,
        after_digest: Vec<u8>,
        diff_lines: Vec<String>,
    },
    Delete {
        before_digest: Vec<u8>,
        diff_lines: Vec<String>,
    },
    Move {
        dst_path: String,
        dst_canonical: PathBuf,
        before_digest: Vec<u8>,
        bytes: Vec<u8>,
        diff_lines: Vec<String>,
    },
}

/// One file cell inside a [`ProposedChange`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposedFile {
    pub path: String,
    pub canonical: PathBuf,
    pub op: ProposedOp,
}

impl ProposedFile {
    /// Number of places reported for this file (1 for whole-file create/write/delete/move).
    pub fn places(&self) -> usize {
        match &self.op {
            ProposedOp::Splice { places, .. } => *places,
            ProposedOp::Create { .. }
            | ProposedOp::WriteOver { .. }
            | ProposedOp::WriteNew { .. }
            | ProposedOp::Delete { .. }
            | ProposedOp::Move { .. } => 1,
        }
    }

    /// Approximate in-memory payload bytes held for this planned file.
    pub fn payload_bytes(&self) -> usize {
        match &self.op {
            ProposedOp::Splice { after_bytes, .. }
            | ProposedOp::Create { after_bytes, .. }
            | ProposedOp::WriteOver { after_bytes, .. }
            | ProposedOp::WriteNew { after_bytes, .. } => after_bytes.len(),
            ProposedOp::Move { bytes, .. } => bytes.len(),
            ProposedOp::Delete { .. } => 0,
        }
    }

    /// Signed diff lines for this file.
    pub fn diff_lines(&self) -> &[String] {
        match &self.op {
            ProposedOp::Splice { diff_lines, .. }
            | ProposedOp::Create { diff_lines, .. }
            | ProposedOp::WriteOver { diff_lines, .. }
            | ProposedOp::WriteNew { diff_lines, .. }
            | ProposedOp::Delete { diff_lines, .. }
            | ProposedOp::Move { diff_lines, .. } => diff_lines,
        }
    }

    /// All canonical paths touched by this file operation (source and optional move target).
    pub fn touched_paths(&self) -> Vec<PathBuf> {
        match &self.op {
            ProposedOp::Move { dst_canonical, .. } => {
                vec![self.canonical.clone(), dst_canonical.clone()]
            }
            _ => vec![self.canonical.clone()],
        }
    }

    /// One summary row in the `compose` result text.
    pub fn summary_row(&self) -> String {
        match &self.op {
            ProposedOp::Splice {
                before_digest,
                after_digest,
                places,
                ..
            } => {
                let word = if *places == 1 { "place" } else { "places" };
                format!(
                    "    {}   sha256 {}… -> {}…   {places} {word}",
                    self.path,
                    short_hex(before_digest),
                    short_hex(after_digest)
                )
            }
            ProposedOp::Create { after_digest, .. } | ProposedOp::WriteNew { after_digest, .. } => {
                format!(
                    "    {}   absent -> sha256 {}…   created",
                    self.path,
                    short_hex(after_digest)
                )
            }
            ProposedOp::WriteOver {
                before_digest,
                after_digest,
                ..
            } => format!(
                "    {}   sha256 {}… -> {}…   written whole",
                self.path,
                short_hex(before_digest),
                short_hex(after_digest)
            ),
            ProposedOp::Delete { before_digest, .. } => {
                format!(
                    "    {}   sha256 {}… -> absent",
                    self.path,
                    short_hex(before_digest)
                )
            }
            ProposedOp::Move {
                dst_path,
                before_digest,
                ..
            } => format!(
                "    {} -> {dst_path}   sha256 {}…   moved",
                self.path,
                short_hex(before_digest)
            ),
        }
    }
}

/// Snapshot of a file the script read (and did not edit), checked at `merge` time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadSnapshot {
    pub path: String,
    pub canonical: PathBuf,
    pub digest: Vec<u8>,
}

/// Cached bytes of a file read during one live `compose` script.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadCacheEntry {
    pub path: String,
    pub canonical: PathBuf,
    pub bytes: Vec<u8>,
    pub digest: Vec<u8>,
}

/// One script-proposed change stored under `change:N` for the current session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposedChange {
    pub id: u64,
    pub agent: AgentId,
    pub why: Option<String>,
    pub looks: usize,
    pub files: Vec<ProposedFile>,
    pub read_only: Vec<ReadSnapshot>,
    pub consumed: bool,
}

impl ProposedChange {
    /// Total places across all files in this proposal.
    pub fn total_places(&self) -> usize {
        self.files.iter().map(ProposedFile::places).sum()
    }

    /// Build the harness [`PlannedProposal`] carried in `PlannedCommit` for the box & journal.
    pub fn to_planned(&self) -> PlannedProposal {
        let mut diff = Vec::new();
        for file in &self.files {
            diff.push(format!("--- a/{}", file.path));
            match &file.op {
                ProposedOp::Move { dst_path, .. } => diff.push(format!("+++ b/{dst_path}")),
                ProposedOp::Delete { .. } => diff.push("+++ /dev/null".to_owned()),
                _ => diff.push(format!("+++ b/{}", file.path)),
            }
            diff.extend(file.diff_lines().iter().cloned());
        }
        PlannedProposal {
            id: format!("change:{}", self.id),
            why: self.why.clone(),
            looks: self.looks,
            total_places: self.total_places(),
            files: self
                .files
                .iter()
                .map(|f| PlannedProposalFile {
                    path: f.path.clone(),
                    places: f.places(),
                })
                .collect(),
            diff,
        }
    }

    /// Format the proposed-change block inside `compose`'s result text.
    pub fn format_compose_summary(&self) -> String {
        let fcount = self.files.len();
        let pcount = self.total_places();
        let fword = if fcount == 1 { "file" } else { "files" };
        let pword = if pcount == 1 { "place" } else { "places" };
        let mut out = format!(
            "  proposed change:{}: {fcount} {fword}, {pcount} {pword}\n",
            self.id
        );
        let shown = self.files.len().min(MAX_INLINE_FILES);
        for file in self.files.iter().take(shown) {
            out.push_str(&file.summary_row());
            out.push('\n');
        }
        let more = self.files.len().saturating_sub(shown);
        if more > 0 {
            out.push_str(&format!(
                "    ... {more} more; read change:{} for the diff\n",
                self.id
            ));
        }
        out.push_str(&format!(
            "next: merge {{\"from\": \"change:{}\"}} takes it whole; it is dropped when the session ends",
            self.id
        ));
        out
    }

    /// Render the full unified diff for `read change:N`.
    pub fn render_diff(&self) -> String {
        let fcount = self.files.len();
        let pcount = self.total_places();
        let fword = if fcount == 1 { "file" } else { "files" };
        let pword = if pcount == 1 { "place" } else { "places" };
        let state = if self.consumed { "taken" } else { "proposed" };
        let mut out = format!(
            "# change:{} ({state}, {} looks, {fcount} {fword}, {pcount} {pword})\n",
            self.id, self.looks
        );
        if let Some(why) = self.why.as_deref().filter(|w| !w.trim().is_empty()) {
            out.push_str(&format!("# why: {}\n", why.trim()));
        }
        for file in &self.files {
            out.push_str(&format!("--- a/{}\n", file.path));
            match &file.op {
                ProposedOp::Move { dst_path, .. } => out.push_str(&format!("+++ b/{dst_path}\n")),
                ProposedOp::Delete { .. } => out.push_str("+++ /dev/null\n"),
                _ => out.push_str(&format!("+++ b/{}\n", file.path)),
            }
            for row in file.diff_lines() {
                out.push_str(row);
                out.push('\n');
            }
        }
        out
    }
}

#[derive(Debug, Default)]
struct Inner {
    next_id: u64,
    proposals: BTreeMap<u64, ProposedChange>,
}

/// Shared session-scoped store of script-proposed changes (`change:N`).
#[derive(Clone, Debug, Default)]
pub struct ProposalStore(Arc<Mutex<Inner>>);

impl ProposalStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Store a finished script's proposed change and return its assigned id `N`.
    pub fn insert(
        &self,
        agent: AgentId,
        why: Option<String>,
        looks: usize,
        files: Vec<ProposedFile>,
        read_only: Vec<ReadSnapshot>,
    ) -> ProposedChange {
        let mut inner = self.lock();
        inner.next_id = inner.next_id.saturating_add(1);
        let id = inner.next_id;
        let change = ProposedChange {
            id,
            agent,
            why,
            looks,
            files,
            read_only,
            consumed: false,
        };
        inner.proposals.insert(id, change.clone());
        change
    }

    /// Look up `change:N` by numeric id.
    pub fn get(&self, id: u64) -> Option<ProposedChange> {
        self.lock().proposals.get(&id).cloned()
    }

    /// Mark `change:N` as consumed so it cannot be applied twice.
    pub fn mark_consumed(&self, id: u64) {
        if let Some(entry) = self.lock().proposals.get_mut(&id) {
            entry.consumed = true;
        }
    }

    /// Parse `"change:N"` into `Some(N)`.
    pub fn parse_id(raw: &str) -> Option<u64> {
        raw.strip_prefix("change:")?
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
    }
}

/// Host-side in-memory edit planner injected by `tools::compose` into
/// `ComposeScript` (keeps `compose` decoupled from `tools`/`seen`/`work`).
pub trait EditPlanner: Send {
    /// Snapshot a file the script just read via `read(path)` so both in-memory
    /// edits and `merge` staleness checks know its exact preimage digest.
    fn snapshot_read(&self, path: &str) -> Option<ReadCacheEntry>;

    /// Validate and compute one `edit(...)` call completely in memory (NEVER
    /// writing to disk), refusing any path already in `already_edited`.
    fn plan_edit(
        &self,
        args: &Json,
        already_edited: &[PathBuf],
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<Vec<ProposedFile>, String>;
}

/// Hex encoding of the first 4 bytes (8 hex chars) for compact summary lines.
pub fn short_hex(bytes: &[u8]) -> String {
    bytes.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// Check whether `canonical` is already present in `paths`.
pub fn path_seen(paths: &[PathBuf], canonical: &Path) -> bool {
    paths.iter().any(|p| p == canonical)
}
