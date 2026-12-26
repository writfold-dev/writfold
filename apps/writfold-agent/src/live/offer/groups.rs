//! What a yes shows, each folder once (#1112): a library file and a part of
//! npm are named under the folder they share with the `bin` beside them.
use crate::roots::{named_library, shown};
use std::path::{Path, PathBuf};
use writfold_harness_view::offer_box::{Group, Part};

const NPM: &str = "lib/node_modules/npm";

/// Where a shown path stands: its `PREFIX`, and what it is of it.
enum Of {
    Library(PathBuf, String, String),
    Npm(PathBuf, String),
    Other,
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn of_prefix(path: &Path) -> Of {
    let npm = path
        .ancestors()
        .skip(1)
        .find(|folder| folder.ends_with(NPM));
    if let Some(prefix) = npm.and_then(|npm| npm.ancestors().nth(3)) {
        return Of::Npm(prefix.to_owned(), name(path));
    }
    let folder = path
        .parent()
        .filter(|_| named_library(path) && path.is_file());
    match folder.and_then(|folder| Some((folder.parent()?, folder))) {
        Some((prefix, folder)) => Of::Library(prefix.to_owned(), name(folder), name(path)),
        None => Of::Other,
    }
}

/// One path put among the parts of its `PREFIX`.
enum Add {
    Bin,
    Library(String, String),
    Npm(String),
}

/// What of one `PREFIX` is shown in parts.
#[derive(Default)]
struct Parts {
    bin: bool,
    libraries: Vec<(String, Vec<String>)>,
    npm: Vec<String>,
}

impl Parts {
    fn add(&mut self, add: Add) {
        match add {
            Add::Bin => self.bin = true,
            Add::Library(folder, file) => self.library(folder, file),
            Add::Npm(part) => self.npm.push(part),
        }
    }

    fn library(&mut self, folder: String, file: String) {
        match self.libraries.iter_mut().find(|(of, _)| *of == folder) {
            Some((_, files)) => files.push(file),
            None => self.libraries.push((folder, vec![file])),
        }
    }

    fn said(self) -> Vec<Part> {
        let part = |says: String, names| Part { says, names };
        let bin = self.bin.then(|| part("bin".to_owned(), Vec::new()));
        let libraries = self.libraries.into_iter().map(|(folder, files)| {
            let says = match files.len() {
                1 => format!("{folder}: only this file"),
                n => format!("{folder}: only these {n} files"),
            };
            part(says, files)
        });
        let npm = (!self.npm.is_empty()).then(|| part(format!("{NPM}: only"), self.npm));
        bin.into_iter().chain(libraries).chain(npm).collect()
    }
}

/// The folders of a box, in the order of what they hold first.
pub(super) fn of(paths: &[PathBuf], home: &Path) -> Vec<Group> {
    let held: Vec<PathBuf> = (paths.iter())
        .filter_map(|path| match of_prefix(path) {
            Of::Library(prefix, ..) | Of::Npm(prefix, _) => Some(prefix),
            Of::Other => None,
        })
        .collect();
    let mut all: Vec<(PathBuf, Option<Parts>)> = Vec::new();
    for path in paths {
        let (key, add) = match of_prefix(path) {
            Of::Library(prefix, folder, file) => (prefix, Add::Library(folder, file)),
            Of::Npm(prefix, part) => (prefix, Add::Npm(part)),
            Of::Other => match path.parent().filter(|_| path.ends_with("bin")) {
                Some(prefix) if held.iter().any(|held| held == prefix) => {
                    (prefix.to_owned(), Add::Bin)
                }
                Some(_) | None => {
                    all.push((path.clone(), None));
                    continue;
                }
            },
        };
        let same = |(of, parts): &&mut (PathBuf, Option<Parts>)| *of == key && parts.is_some();
        match all.iter_mut().find(same) {
            Some((_, Some(parts))) => parts.add(add),
            Some((_, None)) | None => {
                let mut parts = Parts::default();
                parts.add(add);
                all.push((key, Some(parts)));
            }
        }
    }
    (all.into_iter())
        .map(|(folder, parts)| Group {
            folder: shown(&folder, home),
            parts: parts.map_or_else(Vec::new, Parts::said),
        })
        .collect()
}

/// The answer that shows them, counting what the box lists.
pub(super) fn answer(paths: &[PathBuf]) -> String {
    let files = paths.iter().filter(|path| path.is_file()).count();
    let folders = paths.len().saturating_sub(files);
    let s = |count: usize| if count == 1 { "" } else { "s" };
    match (folders, files) {
        (1, 0) => "Yes, show this folder".to_owned(),
        (_, 0) => format!("Yes, show these {folders} folders"),
        _ => format!(
            "Yes, show these {folders} folder{} and {files} file{}",
            s(folders),
            s(files)
        ),
    }
}
