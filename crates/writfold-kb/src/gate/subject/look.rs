//! What a dirty path of the subject is, as Git would commit it: its kind
//! and, for a link or a submodule, its object. Nothing here opens what a
//! path leads to: a link is read with `readlink`, a folder is asked for
//! the commit checked out in it, and only regular files are left for Git
//! to hash.
//!
//! The kind follows Git's own rule (`ce_mode_from_stat`). For a tracked
//! path it is the work-tree mode `status` reports, which already holds
//! that rule: where Git does not trust the executable bit or cannot make
//! links (`core.fileMode=false`, `core.symlinks=false`), the index's mode
//! stands. For a path Git does not track yet, a file is executable only
//! when its bit is set and Git trusts the bit.
use super::Subject;
use crate::error::Result;
use crate::workspace::{CANCELLED, budgets, find_repo};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GitExecutable, IndexEntry, KbDirty, KbRepository, kb_commit, kb_config,
};

/// What a path is in a tree of Git.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    File,
    Executable,
    Link,
    Submodule,
}

impl Kind {
    /// The kind a tree entry's mode says. A mode Git no longer writes
    /// (`100664`) is a regular file, as Git reads it.
    pub(crate) fn of(mode: u32) -> Kind {
        match mode {
            0o100_755 => Kind::Executable,
            0o120_000 => Kind::Link,
            0o160_000 => Kind::Submodule,
            _ => Kind::File,
        }
    }

    /// The mode Git writes for it: the word a digest holds.
    pub(crate) fn mode(self) -> &'static str {
        match self {
            Kind::File => "100644",
            Kind::Executable => "100755",
            Kind::Link => "120000",
            Kind::Submodule => "160000",
        }
    }
}

/// One dirty path as the work tree holds it.
pub(super) enum Seen {
    /// Not there: a commit would hold no such path.
    Gone,
    /// A regular file of this kind: Git hashes its bytes.
    Bytes(Kind),
    /// A link or a submodule, with the object Git would store for it.
    Object(Kind, String),
    /// A pipe, a socket, a device: nothing Git can store.
    Other,
}

/// The look at the dirty paths of one subject.
pub(super) struct Look<'a> {
    pub(super) git: &'a GitExecutable<'a>,
    pub(super) subject: &'a Subject,
    /// Whether the repository's object ids are SHA-256 and not SHA-1.
    sha256: bool,
    /// What Git said of trusting the file system here, once asked.
    trusted: Vec<(&'static str, bool)>,
}

impl<'a> Look<'a> {
    /// A look at the subject whose HEAD is `commit`: its id says which
    /// hash the repository names objects by.
    pub(super) fn new(git: &'a GitExecutable<'a>, subject: &'a Subject, commit: &str) -> Self {
        Look {
            git,
            subject,
            sha256: commit.len() == 64,
            trusted: Vec::new(),
        }
    }

    /// What `entry` is now.
    pub(super) fn at(&mut self, entry: &KbDirty) -> Result<Seen> {
        let file = self.subject.top.join(&entry.path);
        let Ok(meta) = std::fs::symlink_metadata(&file) else {
            return Ok(Seen::Gone);
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Ok(Seen::Object(Kind::Link, self.link(&file)?));
        }
        if kind.is_dir() {
            // A folder is a path of its own only as a repository; the
            // files under any other are dirty paths themselves.
            let tracked = entry.mode.map(Kind::of) == Some(Kind::Submodule);
            return Ok(match self.checked_out(&file)? {
                Some(commit) => Seen::Object(Kind::Submodule, commit),
                // A submodule Git tracks is there, whatever its commit is.
                None if tracked => Seen::Object(Kind::Submodule, "unreadable".to_owned()),
                None => Seen::Gone,
            });
        }
        if !kind.is_file() {
            return Ok(Seen::Other);
        }
        let bit = meta.permissions().mode() & 0o100 != 0;
        Ok(Seen::Bytes(match entry.mode.map(Kind::of) {
            // Tracked: Git said what it would commit this file as.
            Some(as_git @ (Kind::File | Kind::Executable | Kind::Link)) => as_git,
            _ if bit && self.trusts("core.fileMode")? => Kind::Executable,
            _ => Kind::File,
        }))
    }

    /// What the file of `entry`, a path Git was told not to look at, is
    /// now. Git says nothing of such a path, so its kind is made by Git's
    /// rule here: the index's mode stands where Git does not trust the
    /// executable bit or cannot make links.
    pub(super) fn hidden(&mut self, entry: &IndexEntry) -> Result<Seen> {
        let file = self.subject.top.join(&entry.path);
        let Ok(meta) = std::fs::symlink_metadata(&file) else {
            return Ok(Seen::Gone);
        };
        let (kind, held) = (meta.file_type(), Kind::of(entry.mode));
        if kind.is_symlink() {
            return Ok(Seen::Object(Kind::Link, self.link(&file)?));
        }
        if kind.is_dir() {
            return Ok(match self.checked_out(&file)? {
                Some(commit) => Seen::Object(Kind::Submodule, commit),
                // A submodule that is not checked out is as committed.
                None if held == Kind::Submodule => Seen::Object(held, entry.id.clone()),
                None => Seen::Gone,
            });
        }
        if !kind.is_file() {
            return Ok(Seen::Other);
        }
        let by_bit = match meta.permissions().mode() & 0o100 {
            0 => Kind::File,
            _ => Kind::Executable,
        };
        Ok(Seen::Bytes(match held {
            Kind::Link if !self.trusts("core.symlinks")? => Kind::Link,
            Kind::File | Kind::Executable if by_bit == held => held,
            Kind::File | Kind::Executable if !self.trusts("core.fileMode")? => held,
            _ if by_bit == Kind::Executable && !self.trusts("core.fileMode")? => Kind::File,
            _ => by_bit,
        }))
    }

    /// The blob Git would store for the link at `file`: the text it
    /// holds, unfiltered. Made here: no Git is started for a link.
    fn link(&self, file: &Path) -> Result<String> {
        use std::os::unix::ffi::OsStrExt as _;
        let text = std::fs::read_link(file)?;
        Ok(super::blob::id(text.as_os_str().as_bytes(), self.sha256))
    }

    /// The commit checked out in the repository at `folder`, which is
    /// what Git records for a submodule; `None` when the folder is no
    /// repository of its own or has no commit yet.
    fn checked_out(&self, folder: &Path) -> Result<Option<String>> {
        let Some(repo) = find_repo(folder)?.filter(|repo| repo.work_tree == folder) else {
            return Ok(None);
        };
        let inner = KbRepository {
            git_dir: &repo.git_dir,
            work_tree: None,
            programs: Programs::Checked,
        };
        let commit = kb_commit(self.git, inner, "HEAD", budgets()?, &CANCELLED)?;
        Ok(commit.map(|id| id.as_str().to_owned()))
    }

    /// Whether Git trusts what the file system says of `key`'s matter in
    /// this repository (`core.fileMode`: the executable bit;
    /// `core.symlinks`: links), true when unset. Each is asked once, and
    /// only when a file's kind depends on it.
    fn trusts(&mut self, key: &'static str) -> Result<bool> {
        if let Some((_, known)) = self.trusted.iter().find(|(asked, _)| *asked == key) {
            return Ok(*known);
        }
        let reads = self.subject.reads();
        let said = kb_config(self.git, reads, key, budgets()?, &CANCELLED)?;
        let no = ["false", "no", "off", "0"];
        let trusted = !said.is_some_and(|value| no.contains(&value.to_ascii_lowercase().as_str()));
        self.trusted.push((key, trusted));
        Ok(trusted)
    }
}
