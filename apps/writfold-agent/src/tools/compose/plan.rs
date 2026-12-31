//! In-memory `edit` planning for `compose` scripts (#1865).
//!
//! Validates every edit inside the agent's work tree (or session work folders)
//! without writing a single byte to disk: checks reserved paths, refuses two
//! passes on the same file, runs the proved `native::splice::batch::apply_all`
//! in memory, and records preimage digests + signed diff rows for `change:N`.
use crate::compose::proposal::{EditPlanner, ProposedFile, ProposedOp, ReadCacheEntry, path_seen};
use crate::seen::digest;
use crate::tools::edit::many::{refusal, replacements};
use crate::tools::{bytes_of, landed, read};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use writfold_core::native::run::violates;
use writfold_core::native::splice::View;
use writfold_core::native::splice::batch::{Edited, Replace, apply_all};
use writfold_harness::id::AgentId;

/// Host-side in-memory edit planner bound to one agent's tree and KB.
pub(super) struct HostEditPlanner {
    pub agent: AgentId,
    pub tree: PathBuf,
    pub kb: PathBuf,
    pub trees: crate::trees::Trees,
    pub work: crate::work::Folders,
}

impl HostEditPlanner {
    fn root_for(&self, subject: &str) -> Result<PathBuf, String> {
        match self.work.named(subject) {
            Some(folder) => Ok(folder),
            None => self.trees.root(self.agent, &self.tree),
        }
    }

    fn check_not_reserved(&self, subject: &str, file: &Path, tree: &Path) -> Result<(), String> {
        let own_kb = self.trees.kb_for(self.agent, &self.tree, &self.kb);
        let kb = std::fs::canonicalize(&own_kb).unwrap_or(own_kb);
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if crate::work::evidence(file, &kb) {
            return Err(crate::work::evidence_refusal(subject));
        }
        let inside_reserved = file
            .strip_prefix(tree)
            .ok()
            .is_some_and(|rel| violates(true, landed(rel, tree, &kb)));
        let folder_reserved =
            self.work.named(subject).is_some() && crate::work::reserved(file, &self.tree, &kb);
        if inside_reserved || folder_reserved || crate::roots::own::inside(file, home.as_deref()) {
            return Err(format!(
                "refused: {subject} is in a reserved place (.git, .writfold/, the KB or ~/.config/writfold) that no tool writes"
            ));
        }
        Ok(())
    }

    fn resolve_existing(&self, subject: &str) -> Result<PathBuf, String> {
        let root = self.root_for(subject)?;
        let tree = std::fs::canonicalize(&root).map_err(|why| why.to_string())?;
        let file =
            std::fs::canonicalize(root.join(subject)).map_err(|why| format!("{subject}: {why}"))?;
        let regular = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file());
        if !file.starts_with(&tree) || !regular {
            return Err(format!("error: {subject} is not a file in the work tree"));
        }
        self.check_not_reserved(subject, &file, &tree)?;
        Ok(file)
    }

    fn resolve_new(&self, subject: &str) -> Result<PathBuf, String> {
        let root = self.root_for(subject)?;
        let tree = std::fs::canonicalize(&root).map_err(|why| why.to_string())?;
        let raw = Path::new(subject);
        let rel = if raw.is_absolute() {
            raw.strip_prefix(&tree)
                .map_err(|_| format!("error: {subject} is outside the work tree"))?
        } else {
            raw
        };
        let mut built = tree.clone();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => built.push(part),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "error: {subject} cannot climb out of the work tree"
                    ));
                }
            }
        }
        if built == tree {
            return Err(format!("error: {subject} is not a file path"));
        }
        self.check_not_reserved(subject, &built, &tree)?;
        Ok(built)
    }

    fn bytes_and_digest(
        &self,
        subject: &str,
        canonical: &Path,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        if let Some(cached) = read_cache.get(canonical) {
            return Ok((cached.bytes.clone(), cached.digest.clone()));
        }
        let bytes = bytes_of(canonical).map_err(|why| format!("{subject}: {why}"))?;
        if bytes.len() as u64 > read::MOST {
            return Err(format!(
                "refused: {subject} is larger than the {} MiB limit",
                read::MOST >> 20
            ));
        }
        let hash = digest(&bytes);
        Ok((bytes, hash))
    }

    fn plan_one(
        &self,
        path: &str,
        obj: &Json,
        taken: &mut Vec<PathBuf>,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<ProposedFile, String> {
        if path.is_empty() {
            return Err("edit: missing `path`".into());
        }
        let has = |k: &str| obj.get(k).is_some();
        let kinds = usize::from(has("before") || has("after"))
            + usize::from(has("edits"))
            + usize::from(has("create"))
            + usize::from(has("write"))
            + usize::from(has("delete"))
            + usize::from(has("move"));
        if kinds != 1 {
            return Err(
                "edit: give exactly one of `before`/`after`, `edits`, `create`, `write`, `delete`, or `move`"
                    .into(),
            );
        }
        if let Some(text) = obj.get("create") {
            let text = text.as_str().ok_or("edit: `create` must be a string")?;
            return self.plan_create(path, text, taken);
        }
        if let Some(text) = obj.get("write") {
            let text = text.as_str().ok_or("edit: `write` must be a string")?;
            return self.plan_write(path, text, taken, read_cache);
        }
        if let Some(del) = obj.get("delete") {
            if del.as_bool() != Some(true) {
                return Err("edit: `delete` must be true".into());
            }
            return self.plan_delete(path, taken, read_cache);
        }
        if let Some(dst) = obj.get("move") {
            let dst = dst
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("edit: `move` must be a non-empty destination path")?;
            return self.plan_move(path, dst, taken, read_cache);
        }
        let edits = replacements(obj)?;
        self.plan_splice(path, &edits, taken, read_cache)
    }

    fn plan_splice(
        &self,
        path: &str,
        edits: &[Replace],
        taken: &mut Vec<PathBuf>,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<ProposedFile, String> {
        let canonical = self.resolve_existing(path)?;
        check_single_pass(path, &canonical, taken)?;
        let (bytes, was) = self.bytes_and_digest(path, &canonical, read_cache)?;
        let after_bytes = match apply_all(&bytes, edits, View::None, &was, 0) {
            Edited::Applied(out) => out,
            Edited::Refused(balk, at) => return Err(refusal(balk, None, path, &bytes, edits, at)),
        };
        let after_digest = digest(&after_bytes);
        let diff_lines = splice_diff_lines(edits);
        taken.push(canonical.clone());
        Ok(ProposedFile {
            path: path.to_owned(),
            canonical,
            op: ProposedOp::Splice {
                before_digest: was,
                after_bytes,
                after_digest,
                places: edits.len(),
                diff_lines,
            },
        })
    }

    fn plan_create(
        &self,
        path: &str,
        text: &str,
        taken: &mut Vec<PathBuf>,
    ) -> Result<ProposedFile, String> {
        let canonical = self.resolve_new(path)?;
        check_single_pass(path, &canonical, taken)?;
        if canonical.symlink_metadata().is_ok() {
            return Err(format!("refused: {path} already exists"));
        }
        let after_bytes = text.as_bytes().to_vec();
        let after_digest = digest(&after_bytes);
        let diff_lines = signed_lines("+", text);
        taken.push(canonical.clone());
        Ok(ProposedFile {
            path: path.to_owned(),
            canonical,
            op: ProposedOp::Create {
                after_bytes,
                after_digest,
                diff_lines,
            },
        })
    }

    fn plan_write(
        &self,
        path: &str,
        text: &str,
        taken: &mut Vec<PathBuf>,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<ProposedFile, String> {
        let after_bytes = text.as_bytes().to_vec();
        let after_digest = digest(&after_bytes);
        if let Ok(canonical) = self.resolve_existing(path) {
            check_single_pass(path, &canonical, taken)?;
            let (old_bytes, was) = self.bytes_and_digest(path, &canonical, read_cache)?;
            let mut diff_lines = signed_lines("-", &String::from_utf8_lossy(&old_bytes));
            diff_lines.extend(signed_lines("+", text));
            taken.push(canonical.clone());
            return Ok(ProposedFile {
                path: path.to_owned(),
                canonical,
                op: ProposedOp::WriteOver {
                    before_digest: was,
                    after_bytes,
                    after_digest,
                    diff_lines,
                },
            });
        }
        let canonical = self.resolve_new(path)?;
        check_single_pass(path, &canonical, taken)?;
        let diff_lines = signed_lines("+", text);
        taken.push(canonical.clone());
        Ok(ProposedFile {
            path: path.to_owned(),
            canonical,
            op: ProposedOp::WriteNew {
                after_bytes,
                after_digest,
                diff_lines,
            },
        })
    }

    fn plan_delete(
        &self,
        path: &str,
        taken: &mut Vec<PathBuf>,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<ProposedFile, String> {
        let canonical = self.resolve_existing(path)?;
        check_single_pass(path, &canonical, taken)?;
        let (old_bytes, was) = self.bytes_and_digest(path, &canonical, read_cache)?;
        let diff_lines = signed_lines("-", &String::from_utf8_lossy(&old_bytes));
        taken.push(canonical.clone());
        Ok(ProposedFile {
            path: path.to_owned(),
            canonical,
            op: ProposedOp::Delete {
                before_digest: was,
                diff_lines,
            },
        })
    }

    fn plan_move(
        &self,
        src: &str,
        dst: &str,
        taken: &mut Vec<PathBuf>,
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<ProposedFile, String> {
        let src_canon = self.resolve_existing(src)?;
        let dst_canon = self.resolve_new(dst)?;
        check_single_pass(src, &src_canon, taken)?;
        check_single_pass(dst, &dst_canon, taken)?;
        if src_canon == dst_canon {
            return Err(format!("refused: {src} and {dst} are the same file"));
        }
        if dst_canon.symlink_metadata().is_ok() {
            return Err(format!("refused: {dst} already exists"));
        }
        if dev_of_ancestor(&src_canon) != dev_of_ancestor(&dst_canon) {
            return Err(format!(
                "refused: cannot move {src} to {dst} across two file systems"
            ));
        }
        let (bytes, was) = self.bytes_and_digest(src, &src_canon, read_cache)?;
        taken.push(src_canon.clone());
        taken.push(dst_canon.clone());
        Ok(ProposedFile {
            path: src.to_owned(),
            canonical: src_canon,
            op: ProposedOp::Move {
                dst_path: dst.to_owned(),
                dst_canonical: dst_canon,
                before_digest: was,
                bytes,
                diff_lines: vec![format!("rename from {src}"), format!("rename to {dst}")],
            },
        })
    }
}

impl EditPlanner for HostEditPlanner {
    fn snapshot_read(&self, path: &str) -> Option<ReadCacheEntry> {
        if crate::read_address::is_addressed(path) {
            return None;
        }
        let root = self.root_for(path).ok()?;
        let canonical = std::fs::canonicalize(root.join(path)).ok()?;
        if !std::fs::metadata(&canonical).is_ok_and(|m| m.is_file()) {
            return None;
        }
        let bytes = bytes_of(&canonical).ok()?;
        if bytes.len() as u64 > read::MOST {
            return None;
        }
        let hash = digest(&bytes);
        Some(ReadCacheEntry {
            path: path.to_owned(),
            canonical,
            bytes,
            digest: hash,
        })
    }

    fn plan_edit(
        &self,
        args: &Json,
        already_edited: &[PathBuf],
        read_cache: &BTreeMap<PathBuf, ReadCacheEntry>,
    ) -> Result<Vec<ProposedFile>, String> {
        let mut taken = already_edited.to_vec();
        if let Some(list) = args.get("changes") {
            let list = list
                .as_array()
                .ok_or("edit: `changes` must be a list of file changes")?;
            if list.is_empty() {
                return Err("edit: `changes` is empty".into());
            }
            let mut out = Vec::with_capacity(list.len());
            for item in list {
                let p = item["path"]
                    .as_str()
                    .ok_or("edit: each entry of `changes` needs `path`")?;
                out.push(self.plan_one(p, item, &mut taken, read_cache)?);
            }
            return Ok(out);
        }
        let path = args["path"].as_str().ok_or("edit: missing `path`")?;
        Ok(vec![self.plan_one(path, args, &mut taken, read_cache)?])
    }
}

fn check_single_pass(path: &str, canonical: &Path, taken: &[PathBuf]) -> Result<(), String> {
    if path_seen(taken, canonical) {
        return Err(format!(
            "refused: {path} was already edited in this script; a script cannot edit one file in two passes"
        ));
    }
    Ok(())
}

fn splice_diff_lines(edits: &[Replace]) -> Vec<String> {
    let mut out = Vec::new();
    for rep in edits {
        let before = String::from_utf8_lossy(&rep.before);
        let after = String::from_utf8_lossy(&rep.after);
        out.extend(signed_lines("-", &before));
        out.extend(signed_lines("+", &after));
    }
    out
}

fn signed_lines(sign: &str, text: &str) -> Vec<String> {
    text.lines().map(|row| format!("{sign} {row}")).collect()
}

fn dev_of_ancestor(path: &Path) -> Option<u64> {
    let mut cur = Some(path);
    while let Some(at) = cur {
        if let Ok(meta) = std::fs::metadata(at) {
            return Some(meta.dev());
        }
        cur = at.parent();
    }
    None
}
