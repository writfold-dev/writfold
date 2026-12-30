//! Session picture store and shared picture state (#1592, #1593, #1577).
//!
//! One lock guards `native::picture::admit`, the session's byte budget, and
//! each agent's fresh-picture door. The store's one writer takes the read's
//! held `Claimed` permit, writes a temporary file, fsyncs it, atomically
//! renames it to `<sha256>`, and fsyncs the directory before any result line
//! names it.
pub mod state;
pub mod store;
#[cfg(test)]
pub(crate) mod tests;

pub use state::{Admitted, Recovered, refusal_message};
#[cfg(test)]
pub use store::WriteStage;
pub use store::{FaultHook, PictureJournal};

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use writfold_core::native::picture::{Limits, Takes};
use writfold_harness::id::AgentId;

/// Fixed limits from `docs/rfcs/2026-12-26-pictures-as-content.md`.
pub const LIMITS: Limits = Limits {
    bytes: 1_048_576,
    side: 4_096,
    pixels: 8_847_360,
    store: 268_435_456,
    fresh: 4,
    bar: 2,
};

/// At most 8 pictures carried in one request; shedding leaves the newest 4.
pub const MAX_CARRIED: usize = 8;
pub const KEEP_AFTER_SHED: usize = 4;

/// Fixed detail level sent on the Responses wire (constant across requests).
pub const IMAGE_DETAIL: &str = "high";

/// Where a session's pictures live: `<git-dir>/writfold/pictures/<session>`.
pub fn dir(git_dir: &Path, session: &str) -> PathBuf {
    git_dir.join("writfold").join("pictures").join(session)
}

/// Lowercase 64-character SHA-256 hex digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `hex` is a valid lowercase 64-char SHA-256 digest (no path separators).
pub fn is_valid_digest(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) struct Inner {
    pub(crate) dir: Option<PathBuf>,
    pub(crate) limits: Limits,
    pub(crate) stored_bytes: u64,
    pub(crate) on_disk: BTreeSet<String>,
    pub(crate) fresh: BTreeMap<AgentId, usize>,
    pub(crate) models: BTreeMap<AgentId, String>,
    pub(crate) default_model: Option<String>,
    pub(crate) accepted: BTreeSet<(String, String)>,
    pub(crate) failures: BTreeMap<(String, String), BTreeSet<u64>>,
    pub(crate) next_request: u64,
    pub(crate) journal: Option<Arc<dyn PictureJournal + Send + Sync>>,
    pub(crate) fault: Option<FaultHook>,
}

impl Default for Inner {
    fn default() -> Self {
        Inner {
            dir: None,
            limits: LIMITS,
            stored_bytes: 0,
            on_disk: BTreeSet::new(),
            fresh: BTreeMap::new(),
            models: BTreeMap::new(),
            default_model: None,
            accepted: BTreeSet::new(),
            failures: BTreeMap::new(),
            next_request: 0,
            journal: None,
            fault: None,
        }
    }
}

/// Shared session picture handle used by `read`, the provider adapter, and replay.
#[derive(Clone)]
pub struct Pictures(pub(crate) Arc<Mutex<Inner>>);

impl Default for Pictures {
    fn default() -> Self {
        Pictures(Arc::new(Mutex::new(Inner {
            limits: LIMITS,
            ..Inner::default()
        })))
    }
}

impl Pictures {
    /// Open (or re-open) the session picture store under `dir`.
    pub fn in_dir(dir: PathBuf) -> Self {
        Self::in_dir_with_limits(dir, LIMITS)
    }

    /// Open a store with custom limits (used by limit-boundary tests).
    pub fn in_dir_with_limits(dir: PathBuf, limits: Limits) -> Self {
        let (stored_bytes, on_disk) = store::scan_existing(&dir);
        Pictures(Arc::new(Mutex::new(Inner {
            dir: Some(dir),
            limits,
            stored_bytes,
            on_disk,
            ..Inner::default()
        })))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Attach the session's journal log for `picture_sent`/`picture_settled`/`picture_left`.
    pub fn attach_journal(&self, log: Arc<dyn PictureJournal + Send + Sync>) {
        self.lock().journal = Some(log);
    }

    /// Inject a write-stage fault hook for durability ordering tests.
    #[cfg(test)]
    pub fn set_fault(&self, hook: Option<FaultHook>) {
        self.lock().fault = hook;
    }

    /// Store directory, when configured.
    pub fn store_dir(&self) -> Option<PathBuf> {
        self.lock().dir.clone()
    }

    /// Current limits.
    pub fn limits(&self) -> Limits {
        self.lock().limits
    }

    /// Set the default (main) model ID for the session.
    pub fn set_default_model(&self, model: &str) {
        self.lock().default_model = Some(model.to_owned());
    }

    /// Set the model ID used by `agent`.
    pub fn set_model(&self, agent: AgentId, model: &str) {
        let mut inner = self.lock();
        if agent == AgentId::MAIN {
            inner.default_model = Some(model.to_owned());
        }
        inner.models.insert(agent, model.to_owned());
    }

    /// Effective model ID for `agent`.
    pub fn model_for(&self, agent: AgentId) -> Option<String> {
        let inner = self.lock();
        inner
            .models
            .get(&agent)
            .cloned()
            .or_else(|| inner.default_model.clone())
    }

    /// Whether `agent`'s current model takes images (`Takes::Unstated` when unknown).
    pub fn takes_for(&self, agent: AgentId) -> Takes {
        match self.model_for(agent) {
            Some(id) => crate::providers::models::takes(&id),
            None => Takes::Unstated,
        }
    }

    /// Clear `agent`'s fresh-picture door counter once a request carries them.
    pub fn clear_fresh(&self, agent: AgentId) {
        self.lock().fresh.remove(&agent);
    }

    /// Current fresh-picture count for `agent`.
    #[cfg(test)]
    pub fn fresh_count(&self, agent: AgentId) -> usize {
        self.lock().fresh.get(&agent).copied().unwrap_or(0)
    }

    /// Bytes currently stored or reserved in this session.
    #[cfg(test)]
    pub fn stored_bytes(&self) -> u64 {
        self.lock().stored_bytes
    }

    /// Read bytes for `digest` from the store, verifying SHA-256 matches filename.
    pub fn read_verified(&self, digest: &str) -> Option<Vec<u8>> {
        let dir = self.lock().dir.clone()?;
        store::read_verified(&dir, digest)
    }
}
