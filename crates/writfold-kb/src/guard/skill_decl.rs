//! A skill's declaration as the guard sees it (RFC
//! 2026-12-19-skill-load-witness): whether a `.writfold/skills/<id>.toml`
//! declares it, and the digest of its instruction bytes as they are now.
//! The ledger line of a load carries that digest, and `saw:skill:<id>` is
//! judged against it by the proved
//! [`writfold_core::guard::require::load_fact`]. File IO, tested.
use crate::agents::inspect::{instruction_bytes, table_at};
use crate::agents::{DefKind, Instructions};
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};

/// How a skill id stands in the definition files.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Decl {
    /// No file declares it.
    Undeclared,
    /// A file declares it and its bytes cannot be read; why.
    Unreadable(String),
    Declared {
        /// `sha256:<hex>` of the declared instruction bytes now.
        digest: String,
        /// The instruction file, when it is one: its path relative to its
        /// repository (what a read's ledger line names) and as written.
        file: Option<(String, String)>,
    },
}

/// `sha256:<hex>` of some bytes.
pub fn digest_of(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// What declares the skill `id`, looked up from `cwd` (`kb`, the KB root, and the
/// repository enclosing `cwd`).
pub fn declared(kb: &Path, cwd: &Path, id: &str) -> Decl {
    let top = crate::defs::lint::enclosing(kb, cwd);
    let table = table_at(kb, top.as_deref());
    let Some(def) = table.find(DefKind::Skill, id) else {
        return Decl::Undeclared;
    };
    match instruction_bytes(def) {
        Err(why) => Decl::Unreadable(why),
        Ok(bytes) => Decl::Declared {
            digest: digest_of(&bytes),
            file: match &def.instructions {
                Instructions::File(rel) => file_of(&def.top, rel),
                _ => None,
            },
        },
    }
}

pub(crate) fn file_of(top: &Path, rel: &str) -> Option<(String, String)> {
    let real: PathBuf = crate::gate::places::resolve(top, rel).ok()?;
    let in_repo = super::paths::in_repo(&real)?;
    Some((in_repo, rel.to_owned()))
}

/// The host's copy of a declared skill under the repository root `top`.
pub fn host_file(top: &Path, id: &str) -> PathBuf {
    top.join(".claude/skills").join(id).join("SKILL.md")
}
