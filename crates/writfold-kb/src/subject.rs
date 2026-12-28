//! The subject of a gate: a repository, its HEAD commit, and the content of
//! the paths in a gate's scope. The scope digest is the blob comparison of
//! `stale` (design 6.2, step 3) applied to a set of paths: the blob ID of
//! every in-scope path, taking a dirty file's work-tree bytes as the blob
//! Git would store, so committing those bytes later leaves the digest
//! unchanged, and any edit, addition or removal in scope changes it.
//!
//! Each path is held as Git would commit it: its kind (a regular file, an
//! executable one, a link, a submodule) beside its object, so that a
//! change of the executable bit, a file in a link's place or a submodule
//! at another commit is a change. A link is the text it holds, and a
//! submodule the commit checked out in it. Nothing a link points to is
//! opened or read, in the tree or outside it, and only regular files are
//! handed to Git to hash ([`look`]).
use crate::error::{KbError, Result};
use crate::stale::repos as stale_repos;
use crate::workspace::look::SharedLook;
use crate::workspace::{CANCELLED, Workspace, budgets, find_repo, is_root};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_core::scope::{in_scope, in_subject_scope};
use writfold_core::subject::{Pick, pick};
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GateEntry, GitExecutable, KbRepository, gate_ls_tree, kb_diff_tree, kb_status,
};

mod blob;
mod form;
mod look;
pub mod repos;
mod state;
pub use form::{FORM, form_of, form_why, form_word};
pub(crate) use look::Kind;

/// A located subject repository.
#[derive(Clone, Debug)]
pub struct Subject {
    /// The top of its work tree.
    pub top: PathBuf,
    pub git_dir: PathBuf,
    /// The KB map's name for it (an entry for any of its work trees),
    /// else its origin's last path segment, else its main work tree's
    /// directory name: the same for every worktree of one repository.
    pub name: String,
    /// When the subject is a checkout of the KB's repository, the prefix of
    /// the KB's `runs/` folder relative to `top` (e.g. `"runs/"` or
    /// `"kb/runs/"`); `None` for any other repository (#1773).
    pub kb_runs_prefix: Option<String>,
}

impl Subject {
    pub(crate) fn reads(&self) -> KbRepository<'_> {
        KbRepository {
            git_dir: &self.git_dir,
            work_tree: Some(&self.top),
            programs: Programs::Checked,
        }
    }

    /// Whether `path` lies in a gate's subject scope, excluding the KB's
    /// `runs/` folder when this subject holds the KB (#1773).
    pub fn matches(&self, patterns: &[&str], path: &str) -> bool {
        in_subject_scope(patterns, path, self.kb_runs_prefix.as_deref())
    }

    /// Note stating that the KB's `runs/` folder was left out of `patterns`,
    /// when this subject holds the KB and `patterns` would otherwise cover it
    /// (#1773).
    pub fn left_out_runs_note(&self, patterns: &[&str]) -> Option<String> {
        let prefix = self.kb_runs_prefix.as_deref()?;
        let (local, _) = repos::split(patterns);
        let sample = format!("{prefix}run/receipt.json");
        in_scope(&local, &sample).then(|| format!("left out: the run's records ({prefix}**)"))
    }
}

/// The KB's `runs/` prefix inside `repo`, when `repo` is a checkout of `ws`'s
/// KB repository (#1773).
pub(crate) fn runs_prefix_of(ws: &Workspace, repo: &crate::workspace::Repo) -> Option<String> {
    let kb = ws.repo.as_ref()?;
    checkout_of(repo, kb).then(|| format!("{}runs/", kb.prefix))
}

/// The subject: `--repo`, else the repository enclosing the working
/// directory unless it is the KB's own, else the run's recorded worktree
/// when it exists here and is not another checkout of the KB's
/// repository, else the enclosing repository (or the KB's own, for a
/// recorded checkout of it). `None` outside any. The choice is
/// [`writfold_core::subject::pick`].
pub fn locate(
    ws: &Workspace,
    _git: &GitExecutable<'_>,
    explicit: Option<&Path>,
    cwd: &Path,
    recorded: Option<&str>,
) -> Result<Option<Subject>> {
    let found = |dir: &Path| -> Result<Option<crate::workspace::Repo>> {
        match std::fs::canonicalize(dir) {
            Ok(dir) => find_repo(&dir),
            Err(_) => Ok(None),
        }
    };
    let repo = if let Some(dir) = explicit {
        let dir = cwd.join(dir);
        Some(found(&dir)?.ok_or_else(|| {
            KbError::Refused(format!(
                "--repo {} is not in a Git work tree",
                dir.display()
            ))
        })?)
    } else {
        let here = found(cwd)?;
        let kb = ws.repo.as_ref();
        let here_is_kb = (here.as_ref().zip(kb)).is_some_and(|(h, k)| h.work_tree == k.work_tree);
        let recorded = match recorded.map(Path::new).filter(|p| p.is_dir()) {
            Some(dir) => found(dir)?,
            None => None,
        };
        let recorded_is_kb = (recorded.as_ref().zip(kb)).is_some_and(|(r, k)| checkout_of(r, k));
        match pick(
            here.is_some(),
            here_is_kb,
            recorded.is_some(),
            recorded_is_kb,
        ) {
            Pick::Here => here,
            Pick::Recorded => recorded,
            Pick::Kb => kb.cloned(),
            Pick::Nothing => None,
        }
    };
    let Some(repo) = repo else {
        return Ok(None);
    };
    // Named by the map, else by its declaration or first remote (#198).
    let name = stale_repos::mapped_name(Some(ws), &repo.work_tree)
        .or_else(|| crate::declared::clone_name(&ws.root, &repo.git_dir))
        .or_else(|| stale_repos::main_name(&repo.git_dir))
        .or_else(|| {
            repo.work_tree
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "repo".into());
    let kb_runs_prefix = runs_prefix_of(ws, &repo);
    Ok(Some(Subject {
        top: repo.work_tree,
        git_dir: repo.git_dir,
        name,
        kb_runs_prefix,
    }))
}

/// Whether `repo` is a checkout of the KB's repository `kb`: it shares
/// its Git common directory (a linked worktree of the same clone), or it
/// holds a KB at the KB's prefix (another clone of that repository).
fn checkout_of(repo: &crate::workspace::Repo, kb: &crate::workspace::Repo) -> bool {
    let common = |git_dir: &Path| {
        let linked = crate::files::text(git_dir.join("commondir")).ok();
        let dir = linked.map_or_else(|| git_dir.to_path_buf(), |c| git_dir.join(c.trim()));
        std::fs::canonicalize(dir).ok()
    };
    let same_common = common(&repo.git_dir).is_some_and(|c| Some(c) == common(&kb.git_dir));
    same_common || is_root(&repo.work_tree.join(&kb.prefix))
}

/// The commit, its tree, and the work tree's dirty paths with the blob ID
/// each would have (`None`: deleted).
pub struct Snapshot {
    pub commit: GitObjectId,
    tree: Vec<(String, String)>,
    dirty: Vec<(String, Option<String>)>,
    /// The paths that are no plain regular file as the subject stands,
    /// with what they are: the tree's word, but for a dirty path what the
    /// work tree holds now.
    kinds: BTreeMap<String, Kind>,
    /// The paths Git was told not to look at whose files differ from what
    /// the index holds, each with the flags that take the marks off. Their
    /// own bytes are in `dirty`; `git status` shows none of them.
    hidden: Vec<(String, &'static str)>,
    /// The paths left out of the work tree (left alone, and no file), as
    /// sparse checkout leaves them: in the digest as the index holds them,
    /// and not there for a command to see.
    left_out: Vec<String>,
    /// The submodules the last commit or the index registers.
    registered: Vec<String>,
    /// The stores `repo:` scope entries name ([`repos`]).
    others: repos::Trees,
    /// Prefix of the KB's `runs/` folder when the subject holds the KB (#1773).
    kb_runs_prefix: Option<String>,
}

impl Snapshot {
    /// The submodules of the subject, from its top.
    pub(super) fn submodules(&self) -> Vec<String> {
        self.registered.clone()
    }
}

/// One gate's view of a snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scoped {
    /// `sha256:<hex>` over the in-scope paths and their blob IDs.
    pub digest: String,
    pub paths: usize,
    pub dirty: usize,
    /// `sha256:<hex>` over the dirty in-scope paths, when there are any.
    pub dirty_digest: Option<String>,
}

/// Observe HEAD, its tree and the dirty files of the subject. Only dirty
/// files `wanted` accepts are hashed.
pub fn snapshot(
    git: &GitExecutable<'_>,
    subject: &Subject,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<Snapshot> {
    let status = kb_status(git, subject.reads(), ".", budgets()?, &CANCELLED)?;
    state::read(git, subject, wanted, status, None)
}

/// [`snapshot`] with a fresh `git status`, reusing immutable commit trees
/// and SHA-256-verified index listings from `look` (#1760).
pub(crate) fn snapshot_with(
    look: &SharedLook,
    git: &GitExecutable<'_>,
    subject: &Subject,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<Snapshot> {
    let status = kb_status(git, subject.reads(), ".", budgets()?, &CANCELLED)?;
    state::read(git, subject, wanted, status, Some(look))
}

/// [`snapshot`] for a command that only reads: the state it has already seen,
/// if it has ([`crate::look`]). A gate's run and verification use
/// [`snapshot`], which shows that the tree moved.
pub(crate) fn snapshot_held(
    look: &SharedLook,
    git: &GitExecutable<'_>,
    subject: &Subject,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<Snapshot> {
    let status = look.tree_state(git, subject.reads(), ".")?;
    state::read(git, subject, wanted, status, Some(look))
}

/// A tree's entries as paths with their objects, and what each is that
/// is no plain regular file.
fn entries(tree: Vec<GateEntry>) -> (Vec<(String, String)>, BTreeMap<String, Kind>) {
    let kinds = (tree.iter().map(|e| (e, Kind::of(e.mode))))
        .filter(|(_, kind)| *kind != Kind::File)
        .map(|(e, kind)| (e.path.clone(), kind))
        .collect();
    (tree.into_iter().map(|e| (e.path, e.id)).collect(), kinds)
}

/// The tree of `commit` as a snapshot with no dirty paths: what a gate's
/// scope holds at that commit (the handoff check's candidate, #57).
pub fn at_commit(
    git: &GitExecutable<'_>,
    subject: &Subject,
    commit: GitObjectId,
) -> Result<Snapshot> {
    let listed = gate_ls_tree(git, &subject.git_dir, &commit, budgets()?, &CANCELLED)?;
    let (tree, kinds) = entries(listed);
    let registered = state::submodules(&kinds);
    Ok(Snapshot {
        commit,
        tree,
        dirty: Vec::new(),
        kinds,
        hidden: Vec::new(),
        left_out: Vec::new(),
        registered,
        others: repos::Trees::new(),
        kb_runs_prefix: subject.kb_runs_prefix.clone(),
    })
}

impl Snapshot {
    /// The dirty and untracked paths, each with the blob ID its bytes
    /// would have (`None`: deleted).
    pub fn dirty(&self) -> &[(String, Option<String>)] {
        &self.dirty
    }

    /// The blob ID of `path` in the HEAD commit's tree.
    pub fn committed(&self, path: &str) -> Option<&str> {
        self.tree
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, id)| id.as_str())
    }

    /// Read the stores that `scopes` name (`repo:` entries), so
    /// [`Snapshot::scoped`] can fold them in.
    pub fn attach<'a>(
        &mut self,
        git: &GitExecutable<'_>,
        ws: &Workspace,
        scopes: impl IntoIterator<Item = &'a str>,
    ) {
        let names = repos::named(scopes);
        let missing: std::collections::BTreeSet<String> = (names.into_iter())
            .filter(|n| !self.others.contains_key(n))
            .collect();
        self.others.extend(repos::read(git, ws, &missing));
    }

    /// The scope digest and counts for one gate's patterns: the subject's
    /// own paths, then each `repo:` store's, folded in. A store that was not
    /// read makes the digest empty (never the same content).
    pub fn scoped(&self, patterns: &[&str]) -> Scoped {
        let (local, stores) = repos::split(patterns);
        let mut out = self.local(&local);
        if stores.is_empty() {
            return out;
        }
        let mut all = Sha256::new();
        all.update(format!("writfold-gate-scope-repos/{FORM}\n{}\n", out.digest).as_bytes());
        for (store, globs) in &stores {
            let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
            let Some(Some(tree)) = self.others.get(*store) else {
                out.digest = String::new();
                return out;
            };
            for (path, id) in tree.iter().filter(|(p, _)| in_scope(&globs, p)) {
                out.paths += 1;
                all.update(format!("{store}:{path}\0{id}\n").as_bytes());
            }
        }
        out.digest = format!("sha256:{}", crate::hex::hex(&all.finalize()));
        out
    }

    /// The paths a gate's patterns cover at the present state: the
    /// subject's own (committed, then dirty; deleted ones gone), then each
    /// `repo:` store's as `<store>:<path>`; and the stores not read.
    pub fn listed(&self, patterns: &[&str]) -> (Vec<String>, Vec<String>) {
        let (local, stores) = repos::split(patterns);
        let mut out: Vec<String> = self
            .present(&local)
            .into_keys()
            .map(str::to_owned)
            .collect();
        let mut unread = Vec::new();
        for (store, globs) in &stores {
            let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
            match self.others.get(*store) {
                Some(Some(tree)) => out.extend(
                    (tree.iter().filter(|(p, _)| in_scope(&globs, p)))
                        .map(|(p, _)| format!("{store}:{p}")),
                ),
                _ => unread.push((*store).to_owned()),
            }
        }
        (out, unread)
    }

    /// Whether `path` lies in `patterns` for this subject (#1773).
    fn matches(&self, patterns: &[&str], path: &str) -> bool {
        in_subject_scope(patterns, path, self.kb_runs_prefix.as_deref())
    }

    /// In-scope paths and their blob IDs, dirty bytes over committed.
    fn present(&self, patterns: &[&str]) -> BTreeMap<&str, &str> {
        let mut paths: BTreeMap<&str, &str> = self
            .tree
            .iter()
            .filter(|(p, _)| self.matches(patterns, p))
            .map(|(p, id)| (p.as_str(), id.as_str()))
            .collect();
        for (path, id) in self.dirty.iter().filter(|(p, _)| self.matches(patterns, p)) {
            match id {
                Some(id) => paths.insert(path, id),
                None => paths.remove(path.as_str()),
            };
        }
        paths
    }

    /// Whether a command run on this tree would not see `patterns` as the
    /// digest holds them: a path there is hidden from `git status` and
    /// differs from what the index holds, or is not checked out. A run on
    /// such a tree is `unknown`.
    pub fn hides(&self, patterns: &[&str]) -> bool {
        let hidden = self.hidden.iter().map(|(path, _)| path);
        (hidden.chain(&self.left_out)).any(|path| self.matches(patterns, path))
    }

    /// What a run on this tree has to say of the digest of `patterns`: the
    /// hidden paths that differ, each with the command that shows it
    /// again, the files that are not checked out, and the files changed
    /// inside a submodule checked out in `subject`, which the digest
    /// leaves out. Read from what the snapshot holds; no Git start.
    pub fn uncovered(&self, subject: &Subject, patterns: &[&str]) -> Vec<String> {
        let hidden: Vec<_> = (self.hidden.iter())
            .filter(|(path, _)| self.matches(patterns, path))
            .collect();
        let mut notes: Vec<String> = (hidden.iter().take(3))
            .map(|(path, off)| {
                format!(
                    "{path} is hidden from git status and differs from what Git holds for it: the outcome is unknown; to judge it, show it again: git update-index {off} {path}"
                )
            })
            .collect();
        notes.extend((hidden.len() > 3).then(|| {
            format!(
                "{} more paths in scope are hidden from git status and differ; git ls-files -v marks them with a small letter or an S",
                hidden.len() - 3
            )
        }));
        notes.extend(self.not_seen(patterns));
        notes.extend(subject.left_out_runs_note(patterns));
        let checked_out = |path: &&str| {
            let inner = subject.top.join(path).join(".git");
            inner.symlink_metadata().is_ok()
        };
        let paths = self.present(patterns);
        let inside: Vec<&str> = (paths.keys().copied())
            .filter(|path| self.kinds.get(*path) == Some(&Kind::Submodule))
            .filter(checked_out)
            .collect();
        let shown = inside[..inside.len().min(3)].join(", ");
        let more = if inside.len() > 3 { ", ..." } else { "" };
        let s = if inside.len() == 1 { "" } else { "s" };
        notes.extend((!inside.is_empty()).then(|| {
            format!(
                "{} submodule{s} in scope ({shown}{more}): what is changed inside a submodule and not committed there is not covered",
                inside.len()
            )
        }));
        notes
    }

    /// The note of a run whose scope reaches files that are not checked
    /// out: how many, up to three by name, and the ways on.
    fn not_seen(&self, patterns: &[&str]) -> Option<String> {
        let out: Vec<&str> = (self.left_out.iter())
            .filter(|path| self.matches(patterns, path))
            .map(String::as_str)
            .collect();
        let shown = out.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        let more = if out.len() > 3 { ", ..." } else { "" };
        let files = match out.len() {
            0 => return None,
            1 => "1 file that is".to_owned(),
            many => format!("{many} files that are"),
        };
        Some(format!(
            "the command did not see {files} not checked out here ({shown}{more}): the outcome is unknown; check them out (git sparse-checkout add DIR, or git update-index --no-skip-worktree PATH and git checkout -- PATH), or narrow the gate's scope"
        ))
    }

    /// One path of a digest as Git would commit it: its mode, which says
    /// what it is, and its object.
    fn line(&self, path: &str, id: &str) -> String {
        let kind = self.kinds.get(path).copied().unwrap_or(Kind::File);
        format!("{path}\0{}\0{id}\n", kind.mode())
    }

    /// The scope digest and counts over the subject's own patterns.
    fn local(&self, patterns: &[&str]) -> Scoped {
        let paths = self.present(patterns);
        let mut dirty = Sha256::new();
        let mut count = 0;
        for (path, id) in self.dirty.iter().filter(|(p, _)| self.matches(patterns, p)) {
            count += 1;
            let line = match id {
                Some(id) => self.line(path, id),
                None => format!("{path}\0deleted\n"),
            };
            dirty.update(line.as_bytes());
        }
        let mut all = Sha256::new();
        all.update(format!("writfold-gate-scope/{FORM}\n").as_bytes());
        for (path, id) in &paths {
            all.update(self.line(path, id).as_bytes());
        }
        let hex = |d: Sha256| format!("sha256:{}", crate::hex::hex(&d.finalize()));
        Scoped {
            digest: hex(all),
            paths: paths.len(),
            dirty: count,
            dirty_digest: (count > 0).then(|| hex(dirty)),
        }
    }

    /// The in-scope paths that differ from `commit` (committed changes,
    /// then dirty files), or `None` when that commit is not in this clone.
    pub fn changed_since(
        &self,
        git: &GitExecutable<'_>,
        subject: &Subject,
        commit: &str,
        patterns: &[&str],
    ) -> Result<Option<Vec<String>>> {
        let reads = subject.reads();
        let head = self.commit.as_str();
        let Some(mut changed) =
            kb_diff_tree(git, reads, commit, head, ".", budgets()?, &CANCELLED)?
        else {
            return Ok(None);
        };
        changed.retain(|p| self.matches(patterns, p));
        for (path, _) in self.dirty.iter().filter(|(p, _)| self.matches(patterns, p)) {
            if !changed.contains(path) {
                changed.push(path.clone());
            }
        }
        Ok(Some(changed))
    }
}
