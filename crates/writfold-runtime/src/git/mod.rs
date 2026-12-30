//! Exact local immutable Git reads and the KB's own Git calls.
//!
//! The caller admits an executable using its externally supplied profile digest.
//! Matching that digest establishes identity, not independent tool qualification.
//! The native Git, dynamic loader/libraries, Linux procfs and managed repository
//! metadata/object directories are trusted and must remain administratively
//! controlled during each operation. Admission pins directory and executable
//! descriptors, not a snapshot of an adversarially mutable filesystem. This is
//! not a general filesystem sandbox. Standalone loose and ordinary non-promisor
//! packed object stores are supported, with checked regular pack/index entries.
//! The managed config grammar admits core format/boolean settings and harmless
//! remote/branch/user metadata. Linked worktrees, alternates, includes, partial
//! clones, unknown pack entries and other config keys/extensions fail.
//! Each lookup hashes the raw commit and every tree on the selected path; each
//! blob read also hashes its raw bytes with the repository's SHA-1/SHA-256 format.
//! No retained read creates timestamps, validation receipts or authority.
//!
//! The caller explicitly enables permanent process-wide subreaper supervision
//! before executable admission. Each command owns a process group; termination
//! kills that group, reaps its descendants and leader, and drains owned pipes.
//! Pipe EOF or leader exit alone never establishes descendant quiescence.
//! This requires procfs, unchanged subreaper/SIGCHLD handling, no independent
//! reaping of the owned group and no descendants escaping their process group.
//! Arbitrary hostile executables require a stronger sandbox, not this API.
mod admission;
mod command;
mod error;
mod gate;
pub mod gix_read;
pub mod host;
mod index;
mod kb;
mod kb_blame;
mod kb_history;
mod kb_reach;
mod kb_record;
mod kb_renames;
mod kb_revision;
mod kb_spawn;
mod kb_sync;
mod kb_sync_ops;
mod kb_upstream;
mod objects;
mod profile;
pub mod reads;
mod receive;
pub mod stale;
pub mod start;
mod tree;

mod traversal;
pub use admission::{GitExecutable, GitRepository};
pub use error::GitError;
pub use gate::{
    GateEntry, MergeBase, SizedEntry, edit_hash_bytes, gate_hash_paths, gate_ls_tree,
    gate_ls_tree_native, gate_merge_base, gate_worktree_add, gate_worktree_remove, kb_blob_id,
    store_ls_tree, store_ls_tree_native,
};
pub use index::{IndexEntry, gate_index, gate_index_native};
pub use kb::{
    KbCommit, KbDirty, KbRepository, KbStatus, kb_batch_check, kb_commit, kb_config, kb_diff_tree,
    kb_log, kb_ls_files, kb_ls_ignored, kb_ls_tracked, kb_status, statuses_run,
};
pub use kb_blame::{kb_blame_line, kb_diff_tree_u0};
pub use kb_history::{KbMessage, KbWalk, kb_history};
pub use kb_reach::{kb_beyond, kb_unreached};
pub use kb_record::{
    KbAs, KbEntry, KbLook, kb_enable_untracked_cache, kb_fast_import, kb_hash_paths, kb_index_add,
    kb_index_set, kb_look, kb_ref_transaction, kb_vars,
};
pub use kb_renames::{Renames, kb_renames};
pub use kb_revision::kb_revision_commit;
pub use kb_sync::{
    MergeOutcome, PushOutcome, RemoteHeld, SYNC_TIMEOUT, SyncRepo, SyncUpstream,
    kb_sync_diff_files, kb_sync_fetch, kb_sync_is_ancestor, kb_sync_rev_list, kb_sync_rev_parse,
    kb_sync_update_ref, kb_sync_upstream,
};
pub use kb_sync_ops::{
    kb_sync_cat_file, kb_sync_commit_paths, kb_sync_delete_remote_branch, kb_sync_maintenance,
    kb_sync_merge, kb_sync_push, kb_sync_remote_held,
};
pub use kb_upstream::{KbUpstream, kb_anchored, kb_is_ancestor, kb_upstream};
pub use objects::{GitBlob, GitEntry};
pub use receive::{PolicyFile, receive_checkout, receive_files, receive_init, receive_tip};
pub use start::commands_built;
use std::time::Duration;
pub use tree::{
    TreeBlob, pinned_blobs, pinned_blobs_native, pinned_tree, pinned_tree_and_links,
    pinned_tree_and_links_native, resolved_tree,
};
use writfold_domain::ByteCount;

/// Per-command output limits, per-blob bytes, and a total read deadline.
#[derive(Clone, Copy, Debug)]
pub struct GitBudgets {
    stdout: ByteCount,
    stderr: ByteCount,
    blob: ByteCount,
    timeout: Duration,
}

impl GitBudgets {
    pub fn new(stdout: ByteCount, stderr: ByteCount, blob: ByteCount, timeout: Duration) -> Self {
        Self {
            stdout,
            stderr,
            blob,
            timeout,
        }
    }
}
