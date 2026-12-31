//! A commit as the host planned it when the model asked for one (#853).
use super::WorkPlace;
use writfold_core::native::commit::Place;

/// What the host found for a `commit` call. It is journaled with the call, is
/// part of what an answer names, and is what the box shows; the engine gives
/// it to the proved `native::commit::admit`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedCommit {
    /// The work folder it commits in; `None` for the work tree (#1293).
    pub folder: Option<String>,
    /// The branch the commit lands on, the new one when one is asked for;
    /// `None` on a detached `HEAD`.
    pub branch: Option<String>,
    /// The new branch asked for: whether its name is one Git takes, and
    /// whether it exists already.
    pub fresh: Option<(bool, bool)>,
    /// `HEAD` when the call arrived; `None` before the first commit.
    pub parent: Option<String>,
    /// Where each named path lies.
    pub places: Vec<Place>,
    /// Each file the commit would hold, with its added and removed lines.
    pub files: Vec<(String, String)>,
    /// The hooks that exist and will not run.
    pub hooks: Vec<String>,
    /// Why the host will not make it: no repository, or a program the Git
    /// configuration names lies inside the work tree.
    pub barred: Option<String>,
    /// Set for a `worktree` call (#1294), which is planned the same way:
    /// `branch` is the new branch, `parent` the base and `folder` the
    /// repository's work folder.
    pub made: Option<NewTree>,
    /// Set for a `push` call (#858): remote, masked URL, branch, tip and
    /// commits to be sent.
    pub push: Option<PlannedPush>,
    /// Set for a `forward` call (#1313): worktree folder, checked-out
    /// branch, current HEAD, target commit and commits gained.
    pub forward: Option<PlannedForward>,
    /// Set for a `merge {"from": "change:N"}` call (#1865): script-proposed
    /// change metadata and diff lines for the confirmation box and replay.
    pub proposal: Option<PlannedProposal>,
}

/// One file in a script-proposed change (`compose` -> `merge`, #1865).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedProposalFile {
    /// Path relative to the work tree or work folder.
    pub path: String,
    /// Number of edited places (1 for whole-file create/write/delete/move).
    pub places: usize,
}

/// What `merge {"from": "change:N"}` would apply (#1865): exact files,
/// place counts, look count, script `why`, and signed diff rows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedProposal {
    /// Proposal identifier (e.g. `"change:7"`).
    pub id: String,
    /// Optional one-line description from the script's `why`.
    pub why: Option<String>,
    /// How many looks the script performed.
    pub looks: usize,
    /// Total places across all proposed files.
    pub total_places: usize,
    /// Files touched in exact script order.
    pub files: Vec<PlannedProposalFile>,
    /// Signed diff lines shown when the operator toggles `d` or opens `Ctrl+O`.
    pub diff: Vec<String>,
}

/// The worktree a `worktree` call would add, as the host found it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewTree {
    /// The top of the repository it is added to.
    pub repository: String,
    /// The new folder, canonical up to its own name.
    pub path: String,
    /// The base as the model named it.
    pub base: String,
    /// What the new folder is, as a work folder.
    pub place: WorkPlace,
}

/// What a `push` call would send (#858).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedPush {
    /// Resolved remote name.
    pub remote: String,
    /// Remote URL with any embedded credentials masked.
    pub url: String,
    /// Local branch name being pushed.
    pub branch: String,
    /// Full commit OID of `refs/heads/BRANCH` when planned.
    pub tip: String,
    /// Whether the named local branch exists here.
    pub branch_exists: bool,
    /// Whether the named remote is configured.
    pub remote_exists: bool,
    /// Commits to be sent: `(short_id, subject)` pairs.
    pub commits: Vec<(String, String)>,
}

/// What a `forward` call would fast-forward (#1313).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedForward {
    /// Repository worktree folder (canonical).
    pub folder: String,
    /// Checked-out branch name.
    pub branch: String,
    /// Current HEAD OID.
    pub from: String,
    /// Resolved target commit OID.
    pub to: String,
    /// Target ref or commit as named by the model.
    pub target: String,
    /// Commits gained: `(short_id, subject)` pairs.
    pub commits: Vec<(String, String)>,
}
