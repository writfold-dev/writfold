//! The private checkout is disposable, not a process sandbox. Recreate it
//! from local objects and the same raw policy bytes before each gate.
use crate::error::{KbError, Result};
use crate::gate::{def, inputs, subject::Subject};
use crate::workspace::{CANCELLED, budgets};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use writfold_domain::GitObjectId;
use writfold_runtime::git::{
    GitError, GitExecutable, PolicyFile, kb_commit, receive_checkout, receive_files, receive_init,
};

pub(super) struct Scratch {
    base: PathBuf,
    removed: bool,
}

impl Scratch {
    pub fn create() -> Result<Self> {
        Self::create_in(&std::env::temp_dir())
    }

    fn create_in(temp: &Path) -> Result<Self> {
        let root = fs::canonicalize(temp)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let base = root.join(format!("writfold-receive-{}-{nanos}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&base)?;
        Ok(Self {
            base,
            removed: false,
        })
    }

    // Remove the whole private container, not a path below a directory
    // that a preceding gate may have replaced. Reacquire exclusively.
    fn renew(&mut self) -> Result<()> {
        self.close()?;
        fs::DirBuilder::new().mode(0o700).create(&self.base)?;
        self.removed = false;
        Ok(())
    }

    pub fn close(&mut self) -> Result<()> {
        fs::remove_dir_all(&self.base)?;
        self.removed = true;
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.removed
            && let Err(error) = fs::remove_dir_all(&self.base)
        {
            eprintln!(
                "writfold kb: could not remove {}: {error}",
                self.base.display()
            );
        }
    }
}

pub(super) struct Checkout {
    pub subject: Subject,
    pub policy: GitObjectId,
    pub candidate: GitObjectId,
    objects: Vec<PathBuf>,
    files: BTreeMap<PathBuf, PolicyFile>,
}

impl Checkout {
    pub fn prepare(
        git: &GitExecutable<'_>,
        scratch: &Scratch,
        project: String,
        objects: Vec<PathBuf>,
        policy: GitObjectId,
        candidate: GitObjectId,
    ) -> Result<Self> {
        let top = scratch.base.join(&project);
        let subject = Subject {
            git_dir: top.join(".git"),
            top,
            name: project,
            kb_runs_prefix: None,
        };
        receive_init(
            git,
            &subject.top,
            policy.format(),
            &objects,
            budgets()?,
            &CANCELLED,
        )?;
        let found = kb_commit(
            git,
            subject.reads(),
            candidate.as_str(),
            budgets()?,
            &CANCELLED,
        )?;
        if found.as_ref() != Some(&candidate) {
            return Err(KbError::Refused(format!(
                "--candidate {candidate}: not a local commit OID"
            )));
        }
        let files =
            receive_files(git, &subject.git_dir, &policy, budgets()?, &CANCELLED).map_err(|e| {
                match e {
                    GitError::UnsupportedProfile(why) => KbError::Refused(why.into()),
                    GitError::ObjectType => KbError::Refused("unreadable policy blob".into()),
                    other => other.into(),
                }
            })?;
        let files = files
            .into_iter()
            .map(|f| (PathBuf::from(&f.path), f))
            .collect();
        let checkout = Self {
            subject,
            policy,
            candidate,
            objects,
            files,
        };
        checkout.populate(git)?;
        Ok(checkout)
    }

    pub fn reset(&self, git: &GitExecutable<'_>, scratch: &mut Scratch) -> Result<()> {
        scratch.renew()?;
        receive_init(
            git,
            &self.subject.top,
            self.policy.format(),
            &self.objects,
            budgets()?,
            &CANCELLED,
        )?;
        self.populate(git)
    }

    fn populate(&self, git: &GitExecutable<'_>) -> Result<()> {
        receive_checkout(
            git,
            self.subject.reads(),
            &self.candidate,
            &self.policy,
            budgets()?,
            &CANCELLED,
        )?;
        let top = &self.subject.top;
        let own = top.join(".writfold");
        match fs::symlink_metadata(&own) {
            Ok(m) if m.is_dir() => fs::remove_dir_all(&own)?,
            Ok(_) => fs::remove_file(&own)?,
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        fs::create_dir(&own)?;
        for (path, file) in &self.files {
            let path = top.join(path);
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let mode = if file.executable { 0o755 } else { 0o644 };
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(path)?;
            out.write_all(&file.bytes)?;
        }
        Ok(())
    }

    /// Never follow a substituted link, including at a directory boundary.
    fn literal(&self, path: &Path) -> bool {
        let mut at = self.subject.top.clone();
        for part in path.components() {
            at.push(part);
            if !fs::symlink_metadata(&at).is_ok_and(|m| !m.is_symlink()) {
                return false;
            }
        }
        true
    }

    fn unchanged(&self, path: &Path) -> bool {
        let Some(file) = self.files.get(path) else {
            return false;
        };
        let actual = self.subject.top.join(path);
        self.literal(path)
            && fs::symlink_metadata(&actual).is_ok_and(|m| {
                m.is_file() && (m.permissions().mode() & 0o111 != 0) == file.executable
            })
            && crate::files::whole(actual).is_ok_and(|bytes| bytes == file.bytes)
    }

    /// The approved command and its files, including directory membership.
    /// Only this gate's own inputs count toward its post-run drift check.
    pub fn drift(&self, d: &def::Definition) -> Option<String> {
        let dir = Path::new(def::DIR);
        let mut files = d
            .files
            .iter()
            .map(|(p, _)| p)
            .chain(d.instructions.iter().map(|i| &i.path));
        if !self.unchanged(Path::new(&d.path))
            || !files.all(|p| self.unchanged(&dir.join(p)))
            || !d.inputs.iter().all(|i| self.literal(&dir.join(&i.path)))
        {
            return Some(format!("approved definition or files of {} changed", d.id));
        }
        inputs::moved(&d.dir, &d.inputs)
    }

    pub fn validate(&self, required: &super::policy::Required) -> Result<()> {
        if !required.complete {
            return Err(KbError::Refused("incomplete policy definitions".into()));
        }
        for entry in &required.definitions {
            let d = entry
                .as_ref()
                .map_err(|why| KbError::Refused(why.clone()))?;
            if d.argv.is_empty() || d.on_candidate() {
                return Err(KbError::Refused(format!(
                    "gate {}: receive requires a repository command gate, not {}",
                    d.id, d.class
                )));
            }
            if !self.literal(Path::new(&d.workdir)) || !self.subject.top.join(&d.workdir).is_dir() {
                return Err(KbError::Refused(format!(
                    "gate {} needs a workdir inside the checkout without symlinks",
                    d.id
                )));
            }
            if let Some(why) = self.drift(d) {
                return Err(KbError::Refused(why));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod scratch_tests;
