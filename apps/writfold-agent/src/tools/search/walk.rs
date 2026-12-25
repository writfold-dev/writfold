//! The files a search looks at (#533): the regular files under a root of
//! the work tree, in sorted path order, with `.git` left out, what Git
//! ignores counted but not read, and anything that is not a regular file or
//! has a name that is not text counted as unreadable. Tested-only walking:
//! what the counts mean for coverage is the proved
//! `native::receipt::search_cover`.
use super::super::ignored;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The most entries one walk looks at. Like the inventory of `run`, far
/// more than a source tree holds; a home folder holds millions (#871).
const LIMIT: usize = 200_000;
/// And the longest it takes, for a slow disk.
const TIME: Duration = Duration::from_secs(20);

/// What ends a walk early.
pub struct Bounds<'a> {
    pub stop: &'a AtomicBool,
    pub entries: usize,
    pub until: Instant,
}

impl<'a> Bounds<'a> {
    pub fn standard(stop: &'a AtomicBool) -> Self {
        Bounds {
            stop,
            entries: LIMIT,
            until: Instant::now() + TIME,
        }
    }

    fn over(&self, seen: usize) -> Option<Cut> {
        if self.stop.load(Ordering::SeqCst) {
            Some(Cut::Stopped)
        } else if seen >= self.entries {
            Some(Cut::Entries(seen))
        } else if Instant::now() >= self.until {
            Some(Cut::Time(seen))
        } else {
            None
        }
    }
}

/// Why a walk ended before it saw everything, with the entries it looked at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cut {
    Stopped,
    Entries(usize),
    Time(usize),
}

/// What a walk found.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Walked {
    /// Paths relative to the work tree, sorted.
    pub files: Vec<String>,
    /// Files and directories Git ignores, counted and not read; a directory
    /// counts once, whatever it holds.
    pub ignored: u64,
    /// Entries that are not regular files, or whose names are not text.
    pub unreadable: u64,
    /// Set when there is more that was not looked at.
    pub cut: Option<Cut>,
    /// The directory the walk was in when it was cut; empty at the top.
    pub cut_in: String,
    seen: usize,
}

/// What Git ignores in the work tree: paths, with a trailing `/` of an
/// ignored directory taken off. Empty outside a Git work tree, and when Git
/// does not finish within the bounds.
fn ignored_set(tree: &Path, bounds: &Bounds<'_>) -> HashSet<String> {
    let rows = ignored::rows(tree, &|| bounds.over(0).is_some());
    (rows.unwrap_or_default().iter())
        .map(|row| {
            let text = String::from_utf8_lossy(row);
            text.strip_suffix('/').unwrap_or(&text).to_owned()
        })
        .collect()
}

/// One walk: directories nearest the top first, so a walk that is cut has
/// seen what is most likely meant, and each in name order, so one tree gives
/// one result.
struct Walk<'a> {
    ignored: HashSet<String>,
    bounds: &'a Bounds<'a>,
    /// Directories deeper than this hold no path the glob can match.
    depth: usize,
    /// A directory, its path in the tree and how deep it is.
    todo: VecDeque<(PathBuf, String, usize)>,
    out: Walked,
}

impl Walk<'_> {
    fn run(mut self) -> Walked {
        while let Some((dir, rel, depth)) = self.todo.pop_front() {
            if let Err(cut) = self.visit(&dir, &rel, depth) {
                self.out.cut = Some(cut);
                self.out.cut_in = rel;
                break;
            }
        }
        self.out.files.sort_unstable();
        self.out
    }

    fn visit(&mut self, dir: &Path, rel: &str, depth: usize) -> Result<(), Cut> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            self.out.unreadable = self.out.unreadable.saturating_add(1);
            return Ok(());
        };
        let mut below = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            if let Some(cut) = self.bounds.over(self.out.seen) {
                return Err(cut);
            }
            self.out.seen = self.out.seen.saturating_add(1);
            let name = entry.file_name();
            if name == ".git" {
                continue;
            }
            let (Some(name), Ok(kind)) = (name.to_str(), entry.file_type()) else {
                self.out.unreadable = self.out.unreadable.saturating_add(1);
                continue;
            };
            // A path is built only for what is walked into or kept.
            let path = if rel.is_empty() {
                name.to_owned()
            } else {
                format!("{rel}/{name}")
            };
            // An ignored directory counts once and is not descended (#955).
            if self.ignored.contains(&path) {
                self.out.ignored = self.out.ignored.saturating_add(1);
            } else if kind.is_dir() {
                if depth < self.depth {
                    below.push((entry.path(), path, depth.saturating_add(1)));
                }
            } else if kind.is_file() {
                self.out.files.push(path);
            } else {
                // A link or a device: not read, and said so.
                self.out.unreadable = self.out.unreadable.saturating_add(1);
            }
        }
        below.sort_unstable_by(|a, b| a.1.cmp(&b.1));
        self.todo.extend(below);
        Ok(())
    }
}

/// How deep under the tree a path that matches `glob` can be: its slashes,
/// or any depth with a `**`, no slash or no glob. What lies deeper cannot
/// match, so a listing that did not go there is still complete.
fn deepest(glob: Option<&str>) -> usize {
    glob.filter(|glob| glob.contains('/') && !glob.contains("**"))
        .map_or(usize::MAX, |glob| glob.matches('/').count())
}

/// The files under `root` (a path inside `tree`) that `glob` could match,
/// sorted by path.
pub fn files(tree: &Path, root: &Path, glob: Option<&str>, bounds: &Bounds<'_>) -> Walked {
    walked(tree, root, glob, (bounds, true))
}

/// [`files`] for a folder beyond the trees: Git is not run there, so nothing
/// is known to be ignored.
pub fn without_git(tree: &Path, root: &Path, glob: Option<&str>, bounds: &Bounds<'_>) -> Walked {
    walked(tree, root, glob, (bounds, false))
}

fn walked(
    tree: &Path,
    root: &Path,
    glob: Option<&str>,
    (bounds, git): (&Bounds<'_>, bool),
) -> Walked {
    let rel = root.strip_prefix(tree).ok().and_then(Path::to_str);
    if root.is_file() {
        return Walked {
            files: rel.map(str::to_owned).into_iter().collect(),
            ..Walked::default()
        };
    }
    let rel = rel.unwrap_or("");
    let depth = if rel.is_empty() {
        0
    } else {
        rel.matches('/').count().saturating_add(1)
    };
    Walk {
        ignored: match git {
            true => ignored_set(tree, bounds),
            false => HashSet::new(),
        },
        bounds,
        depth: deepest(glob),
        todo: VecDeque::from([(root.to_path_buf(), rel.to_owned(), depth)]),
        out: Walked::default(),
    }
    .run()
}

/// Whether the file at `path` is one `glob` asks for: by its name when the
/// glob has no `/`, else by its whole path.
pub fn matches(glob: &str, path: &str) -> bool {
    if glob.contains('/') || glob.contains("**") {
        return glob_match(glob, path);
    }
    glob_match(glob, path.rsplit('/').next().unwrap_or(path))
}

/// Whether `path` matches `glob`: `*` and `?` stay inside one name, `**`
/// crosses directories, and `**/` ends at a directory's end.
fn glob_match(glob: &str, path: &str) -> bool {
    fn go(glob: &[u8], text: &[u8]) -> bool {
        match (glob.first(), text.first()) {
            (None, None) => true,
            (Some(b'*'), _) if glob.get(1) == Some(&b'*') => {
                let rest = glob.get(2..).unwrap_or(&[]);
                let (rest, whole) = match rest.strip_prefix(b"/") {
                    Some(rest) => (rest, true),
                    None => (rest, false),
                };
                (0..=text.len())
                    .filter(|n| !whole || *n == 0 || text.get(n.saturating_sub(1)) == Some(&b'/'))
                    .any(|n| go(rest, text.get(n..).unwrap_or(&[])))
            }
            (Some(b'*'), _) => {
                let rest = glob.get(1..).unwrap_or(&[]);
                (0..=text.len())
                    .take_while(|n| text.get(..*n).is_some_and(|head| !head.contains(&b'/')))
                    .any(|n| go(rest, text.get(n..).unwrap_or(&[])))
            }
            (Some(b'?'), Some(c)) if *c != b'/' => {
                go(glob.get(1..).unwrap_or(&[]), text.get(1..).unwrap_or(&[]))
            }
            (Some(g), Some(c)) if g == c => {
                go(glob.get(1..).unwrap_or(&[]), text.get(1..).unwrap_or(&[]))
            }
            _ => false,
        }
    }
    go(glob.as_bytes(), path.as_bytes())
}
