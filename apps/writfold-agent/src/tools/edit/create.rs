//! `edit PATH {"create": "…"}` (#535): a new file. Whether it may be made
//! is the proved `native::splice::batch::create`: only where nothing is,
//! never over a file, and its bytes are exactly the text; no read is owed.
//! The host's part, tested: the path stays in the work tree and out of the
//! reserved places (the proved `native::run::attribute`), the parent
//! directories are made, and the file appears whole or not at all (written
//! to a temporary file beside it, then linked into place, which refuses a
//! name that is taken).
use super::{Edit, beyond, digest, hex};
use crate::tools::{failed, landed};
use std::io::Write;
use std::path::{Component, Path};
use writfold_core::native::change::cell::{CellAdmit, CellStanding, CellWant, Rule, admit_cell};
use writfold_core::native::run::violates;
use writfold_core::native::splice::batch::{Made, create};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

/// Write `bytes` beside `file`, then link them in under its name: the name
/// is never replaced, and a crash leaves no file or the whole one.
pub(in crate::tools) fn publish_new(
    claimed: &Claimed,
    file: &Path,
    bytes: &[u8],
) -> Result<(), String> {
    claimed.of(Act::Write)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|why| why.to_string())?;
    }
    let dir = file.parent().ok_or("no parent directory")?;
    let name = file.file_name().ok_or("no file name")?.to_string_lossy();
    let temp = dir.join(format!(".{name}.writfold-edit-{}", std::process::id()));
    let result = (|| {
        let mut out = std::fs::File::create_new(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        std::fs::hard_link(&temp, file)
    })();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort cleanup of the temporary name; the outcome is reported"
    )]
    let _ = std::fs::remove_file(&temp);
    result.map_err(|why| why.to_string())?;
    std::fs::File::open(dir)
        .and_then(|dir| dir.sync_all())
        .map_err(|why| why.to_string())
}

/// [`publish_new`] for a judged path beyond the trees: its folders made and
/// the file named through folders held open.
pub(super) fn publish_beyond(claimed: &Claimed, real: &Path, bytes: &[u8]) -> Result<(), String> {
    let folder = beyond::folder_of(claimed, real)?;
    let name = real.file_name().ok_or("no file name")?;
    publish_new(claimed, &beyond::through(&folder).join(name), bytes)
}

impl Edit {
    /// Where a new file at `subject` goes: inside the work tree, with no
    /// way out through `..` or a link, and not in a reserved place.
    pub(super) fn new_place(
        &self,
        call: &Call,
        subject: &str,
    ) -> Result<std::path::PathBuf, String> {
        let root = self.root_of(call, subject)?;
        let relative = Path::new(subject);
        // A work folder's new file is named whole.
        let relative = relative.strip_prefix(&root).unwrap_or(relative);
        let plain = relative
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        if !plain || subject.is_empty() {
            return Err(format!(
                "refused: {subject} is not a path inside the work tree (no `..`, no absolute path)"
            ));
        }
        let tree = std::fs::canonicalize(&root).map_err(|why| why.to_string())?;
        let own_kb = self.trees.kb_for(call.agent, &self.tree, &self.kb);
        let kb = std::fs::canonicalize(&own_kb).unwrap_or(own_kb);
        if violates(true, landed(relative, &tree, &kb))
            || self.kept_in_folder(subject, &tree.join(relative), &kb)
        {
            return Err(format!(
                "refused: {subject} is in a reserved place (.git, .writfold/, the KB or ~/.config/writfold) that no tool writes; policy and KB records change through `kb` verbs or a person"
            ));
        }
        let target = tree.join(relative);
        if crate::work::evidence(&target, &kb) {
            return Err(crate::work::evidence_refusal(subject));
        }
        let mut ancestor = target.parent();
        while let Some(dir) = ancestor.filter(|dir| !dir.exists()) {
            ancestor = dir.parent();
        }
        let inside = ancestor
            .and_then(|dir| std::fs::canonicalize(dir).ok())
            .is_some_and(|dir| dir.starts_with(&tree));
        if inside {
            Ok(target)
        } else {
            Err(format!("refused: {subject} would leave the work tree"))
        }
    }

    /// A new file beyond the trees: the judged path, unless no tool may
    /// write there.
    pub(super) fn new_beyond(
        &self,
        call: &Call,
        subject: &str,
        real: &Path,
    ) -> Result<std::path::PathBuf, String> {
        let kb = self.trees.kb_for(call.agent, &self.tree, &self.kb);
        if crate::work::reserved(real, &self.tree, &kb) || super::written_by_no_tool(real) {
            return Err(super::reserved(subject));
        }
        match crate::work::evidence(real, &kb) {
            true => Err(crate::work::evidence_refusal(subject)),
            false => Ok(real.to_owned()),
        }
    }

    /// Make the file `call.subject` with `text`.
    pub(super) fn create(&self, call: &Call, claims: &Claims<'_>, text: &str) -> Outcome {
        let beyond = match self.root_of(call, &call.subject) {
            Ok(root) => beyond::held((call, claims), Act::Write, (&root, &call.subject)),
            Err(why) => return failed(why),
        };
        let target = match match &beyond {
            Some(real) => self.new_beyond(call, &call.subject, real),
            None => self.new_place(call, &call.subject),
        } {
            Ok(target) => target,
            Err(why) => return failed(why),
        };
        let bytes = match admit_create(&call.subject, target.symlink_metadata().is_ok(), text) {
            Ok(bytes) => bytes,
            Err(why) => return failed(why),
        };
        let claimed = match claims.path(Act::Write, &target) {
            Ok(claimed) => claimed,
            Err(why) => return failed(why),
        };
        let made = match beyond {
            Some(real) => publish_beyond(&claimed, &real, &bytes),
            None => publish_new(&claimed, &target, &bytes),
        };
        if let Err(why) = made {
            return failed(format!("{}: not created: {why}", call.subject));
        }
        let new = digest(&bytes);
        if let Ok(canonical) = std::fs::canonicalize(&target) {
            self.undo.record_edit(
                call.id.0,
                call.agent,
                vec![super::undo::UndoCell {
                    path: call.subject.clone(),
                    canonical: canonical.clone(),
                    preimage: super::undo::Preimage::Absent,
                    after_digest: Some(new.clone()),
                }],
            );
            self.seen.wrote_whole(call.agent, &canonical, new.clone());
        }
        let rows = bytes.iter().filter(|byte| **byte == b'\n').count();
        let made = Did::Created {
            lines: u64::try_from(rows).unwrap_or(u64::MAX),
        };
        Outcome {
            pictures: Vec::new(),
            did: vec![made],
            status: Status::Ok,
            text: format!(
                "{} in {} ({} bytes)\nsha256 {}\n",
                made.words(),
                call.subject,
                bytes.len(),
                hex(&new)
            ),
            receipt: Receipt {
                record: None,
                source: Some(format!("{}@worktree#L1-L{}", call.subject, rows.max(1))),
                coverage: Coverage::Unknown,
                lines: None,
            },
        }
    }
}

fn admit_create(subject: &str, present: bool, text: &str) -> Result<Vec<u8>, String> {
    let standing = if present {
        CellStanding::Moved
    } else {
        CellStanding::Absent
    };
    if let CellAdmit::Refused(_) = admit_cell(true, CellWant::Absent, Rule::Put, standing) {
        return Err(format!(
            "error: {subject} already exists and a create never overwrites; next: read {subject}"
        ));
    }
    match create(present, text.as_bytes()) {
        Made::Created(bytes) => Ok(bytes),
        Made::Exists => Err(format!(
            "error: {subject} already exists and a create never overwrites; next: read {subject}"
        )),
    }
}
