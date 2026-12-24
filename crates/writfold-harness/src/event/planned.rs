//! A commit as the host planned it when the model asked for one (#853).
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
}
