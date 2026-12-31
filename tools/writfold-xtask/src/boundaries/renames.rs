//! A file is replaced by a rename in one place (#1679): the runtime's
//! `fs::replace`. A rename or a hard link anywhere else is refused unless
//! its file is listed here with why. Tests apart. Not seen: a name brought
//! in by `use` and called bare, one inside a macro's arguments, a move that
//! a program the code starts makes, and what a dependency does.
use super::tree::{Source, test_only};
use std::path::{Path, PathBuf};
use syn::visit::{self, Visit};
use syn::{ExprPath, ImplItemFn, Item};

/// The files that may, each with why.
const MAY: [(&str, &str); 10] = [
    ("crates/writfold-runtime/src/fs/replace.rs", "the owner"),
    (
        "crates/writfold-index/src/atomic.rs",
        "several files at once, spec/KbWrite.tla",
    ),
    (
        "crates/writfold-kb/src/write/snapshot.rs",
        "a name that must be new (hard link)",
    ),
    (
        "crates/writfold-kb/src/proposal/mod.rs",
        "a name that must be new (hard link)",
    ),
    (
        "crates/writfold-index/src/index/place.rs",
        "moves a built index and its pointer",
    ),
    (
        "crates/writfold-kb/src/guard/log.rs",
        "rotates a log: a move",
    ),
    (
        "crates/writfold-kb/src/defs/records_identity.rs",
        "moves misnamed record files to canonical paths without overwriting (#1757)",
    ),
    (
        "apps/writfold-agent/src/tools/edit.rs",
        "spec/HarnessEdit.tla",
    ),
    (
        "apps/writfold-agent/src/tools/edit/create.rs",
        "spec/HarnessEdit.tla",
    ),
    (
        "apps/writfold-agent/src/tools/edit/undo.rs",
        "zero-copy preimage hard link before edit (#1739)",
    ),
];

/// Also a name that must be new: the month's usage file.
const NEW_NAME: &str = "apps/writfold-agent/src/usage.rs";

/// The files and lines of `sources` that rename or link a file.
pub fn found(sources: &[Source]) -> Vec<(PathBuf, usize)> {
    let mut found = Vec::new();
    for source in sources {
        let may = (MAY.iter().map(|one| one.0))
            .chain([NEW_NAME])
            .any(|file| source.path.ends_with(Path::new(file)));
        if source.test || may {
            continue;
        }
        let mut seen = Seen(Vec::new());
        seen.visit_file(&source.file);
        found.extend(seen.0.into_iter().map(|line| (source.path.clone(), line)));
    }
    found
}

struct Seen(Vec<usize>);

impl<'ast> Visit<'ast> for Seen {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
            _ => return visit::visit_item(self, item),
        };
        if !test_only(attributes) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if !test_only(&item.attrs) {
            visit::visit_impl_item_fn(self, item);
        }
    }

    /// `fs::rename`, `std::fs::hard_link`, `rustix::fs::renameat`, called
    /// or handed on.
    fn visit_expr_path(&mut self, path: &'ast ExprPath) {
        let mut last = path.path.segments.iter().rev().map(|one| &one.ident);
        if let (Some(name), Some(module)) = (last.next(), last.next())
            && module == "fs"
            && ["rename", "renameat", "renameat_with", "hard_link", "linkat"]
                .iter()
                .any(|one| name == one)
        {
            self.0.push(name.span().start().line);
        }
        visit::visit_expr_path(self, path);
    }
}
