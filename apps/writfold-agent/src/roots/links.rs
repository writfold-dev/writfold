//! A command finds by a name what the operator's shell finds (#1112): the
//! sandbox's `PATH` keeps the operator's order, it has the folder links the
//! shown programs go through, such as a tool manager's `current`, and a name
//! that gets another file inside is said so.
use super::{Roots, offer};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;
use writfold_runtime::contain::library_link;

/// Links followed for one program.
const HOPS: usize = 8;

/// `path` with its folders in the order the operator's `PATH` names them,
/// those it does not name after them in the order they were.
pub fn ordered(path: &[PathBuf], operator: &[PathBuf]) -> Vec<PathBuf> {
    let operator: Vec<PathBuf> = operator.iter().map(|dir| real(dir)).collect();
    let mut all = path.to_vec();
    all.sort_by_key(|dir| {
        let dir = real(dir);
        let at = operator.iter().position(|named| *named == dir);
        at.unwrap_or(operator.len())
    });
    all
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The folder links on the way of the programs in `path` that lead to what
/// is bound, each with where it leads now. Only under `home`: what is
/// outside it the sandbox has already. A link shows nothing that was not
/// bound.
pub fn folder_links(path: &[PathBuf], bound: &[PathBuf], home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let under = path.iter().filter(|dir| dir.starts_with(home));
    let stand: BTreeSet<PathBuf> = under.flat_map(|dir| on_the_way(dir)).collect();
    let linked = |at: &PathBuf| std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_symlink());
    let led = |leads: &PathBuf| {
        (bound.iter()).any(|folder| leads.starts_with(folder) || folder.starts_with(leads))
    };
    (stand.into_iter())
        // One inside a bound folder is there already.
        .filter(|at| at.starts_with(home) && !bound.iter().any(|folder| at.starts_with(folder)))
        .filter(linked)
        .filter_map(|at| {
            let leads = real(&at);
            led(&leads).then_some((at, leads))
        })
        .collect()
}

/// Where folder links stand on the way of one folder's programs, kept until
/// the folder changes.
type Kept = BTreeMap<PathBuf, (SystemTime, BTreeSet<PathBuf>)>;

/// This runs for every command, and a `bin` of thousands of links takes tens
/// of milliseconds to walk: the places found are kept by the folder's time
/// of change. Where each leads is read anew. A link nested in what another
/// once led to can stay as it was found until a restart: it costs that link.
fn on_the_way(dir: &Path) -> BTreeSet<PathBuf> {
    static KEPT: Mutex<Kept> = Mutex::new(BTreeMap::new());
    let changed = std::fs::metadata(dir).and_then(|meta| meta.modified()).ok();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((then, found)) = kept.get(dir)
        && Some(*then) == changed
    {
        return found.clone();
    }
    let mut walk = Walk::default();
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for entry in entries.filter(|entry| entry.file_type().is_ok_and(|t| t.is_symlink())) {
        walk.follow(entry.path());
    }
    if let Some(changed) = changed {
        kept.insert(dir.to_owned(), (changed, walk.found.clone()));
    }
    walk.found
}

/// The folders walked so far, and the folder links met on the way.
#[derive(Default)]
struct Walk {
    folders: HashMap<PathBuf, PathBuf>,
    found: BTreeSet<PathBuf>,
}

impl Walk {
    /// Follow one program's links; `file` lies in a resolved folder.
    fn follow(&mut self, file: PathBuf) {
        let mut at = file;
        for _ in 0..HOPS {
            let Ok(to) = std::fs::read_link(&at) else {
                return;
            };
            let Some(next) = at.parent().map(|folder| folder.join(to)) else {
                return;
            };
            let (Some(folder), Some(name)) = (next.parent(), next.file_name()) else {
                return;
            };
            at = self.folder(folder).join(name);
        }
    }

    /// Where `folder` really is, noting each link from the top down.
    fn folder(&mut self, folder: &Path) -> PathBuf {
        if let Some(known) = self.folders.get(folder) {
            return known.clone();
        }
        // Resolved so far at every step, so `..` is its own parent.
        let mut walked = PathBuf::new();
        for part in folder.components() {
            match part {
                Component::ParentDir => {
                    walked.pop();
                }
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                    walked.push(part);
                }
            }
            if std::fs::symlink_metadata(&walked).is_ok_and(|meta| meta.is_symlink()) {
                self.found.insert(walked.clone());
                walked = real(&walked);
            }
        }
        self.folders.insert(folder.to_owned(), walked.clone());
        walked
    }
}

/// Whether a command can run `file`: it is not under `home`, or what it
/// names is under a bound folder or file.
fn seen(file: &Path, bound: &[PathBuf], home: &Path) -> bool {
    let file = real(file);
    !file.starts_with(home) || bound.iter().any(|shown| file.starts_with(shown))
}

/// What to say when a command that starts `name` gets another file than the
/// operator's shell does, because theirs is not shown.
pub fn other(
    name: &str,
    (operator, inside): (&[PathBuf], &[PathBuf]),
    (bound, home): (&[PathBuf], &Path),
) -> Option<(PathBuf, PathBuf)> {
    let theirs = super::programs::find(name, operator)?;
    if seen(&theirs, bound, home) {
        return None;
    }
    let seen_in = |dir: &PathBuf| {
        super::programs::find(name, std::slice::from_ref(dir))
            .filter(|file| seen(file, bound, home))
    };
    let got = inside.iter().find_map(seen_in)?;
    (real(&got) != real(&theirs)).then_some((theirs, got))
}

impl Roots {
    /// What the shared sandbox binds.
    pub fn tools(&self) -> writfold_runtime::contain::Tools {
        // A library file that is gone, or has become a link elsewhere,
        // is not bound; the next start asks about what is new.
        let bind: Vec<PathBuf> = (self.bind.iter())
            .filter(|path| self.gone(path).is_none())
            .cloned()
            .collect();
        let path = self.search_path();
        let links = home().map_or_else(Vec::new, |home| folder_links(&path, &bind, &home));
        writfold_runtime::contain::Tools {
            bind,
            masked: self.masked.clone(),
            path,
            env: self.env.clone(),
            links,
        }
    }

    /// Why a library that had a yes is not shown now; none for one that is,
    /// and for any other root.
    fn gone(&self, path: &Path) -> Option<&'static str> {
        if !offer::named_library(path) {
            return None;
        }
        let led = (self.led.iter()).find_map(|(link, file)| (link == path).then_some(file));
        if std::fs::canonicalize(path).is_err() {
            Some("it is gone")
        } else if !offer::stands(path) || library_link(path).as_ref() != led {
            Some("it now leads elsewhere")
        } else {
            None
        }
    }

    /// The libraries that had a yes and are not shown now, and why.
    pub fn unshown_libraries(&self) -> Vec<(&Path, &'static str)> {
        (self.bind.iter())
            .filter_map(|path| Some((path.as_path(), self.gone(path)?)))
            .collect()
    }

    /// The folders of the sandbox's `PATH`, in the operator's order.
    pub fn search_path(&self) -> Vec<PathBuf> {
        ordered(&self.path, &operator_path())
    }

    /// The names among `names` that a command starts another file for than
    /// the operator's shell does: theirs, and what the command gets.
    pub fn others<'a>(&self, names: &[&'a str]) -> Vec<(&'a str, PathBuf, PathBuf)> {
        let Some(home) = home() else {
            return Vec::new();
        };
        let operator = operator_path();
        let tools = self.tools();
        let inside = super::programs::dirs(self);
        (names.iter())
            .filter_map(|name| {
                let found = other(name, (&operator, &inside), (&tools.bind, &home))?;
                Some((*name, found.0, found.1))
            })
            .collect()
    }
}

fn operator_path() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).collect()
}

/// The operator's home folder, resolved.
fn home() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(std::fs::canonicalize(&home).unwrap_or(home))
}

#[cfg(test)]
mod tests;
