//! The files a search looks at (#533): the regular files under a root of
//! the work tree, in sorted path order, with `.git` left out, the files Git
//! ignores counted but not read, and anything that is not a regular file or
//! has a name that is not text counted as unreadable. Tested-only walking:
//! what the counts mean for coverage is the proved
//! `native::receipt::search_cover`.
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// What a walk found.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Walked {
    /// Paths relative to the work tree, sorted.
    pub files: Vec<String>,
    /// Files Git ignores, counted and not read.
    pub ignored: u64,
    /// Entries that are not regular files, or whose names are not text.
    pub unreadable: u64,
}

/// What Git ignores in the work tree: paths, with a trailing `/` for a
/// directory that is ignored whole. Empty outside a Git work tree.
fn ignored_set(tree: &Path) -> BTreeSet<String> {
    Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["ls-files", "-oi", "--exclude-standard", "--directory", "-z"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| {
            out.stdout
                .split(|byte| *byte == 0)
                .filter(|row| !row.is_empty())
                .map(|row| String::from_utf8_lossy(row).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// How many regular files lie under `dir`, without reading any.
fn count_under(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => count_under(&entry.path()),
            Ok(kind) if kind.is_file() => 1,
            _ => 0,
        })
        .fold(0, u64::saturating_add)
}

fn visit(tree: &Path, dir: &Path, ignored: &BTreeSet<String>, out: &mut Walked) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        out.unreadable = out.unreadable.saturating_add(1);
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Some(rel) = path
            .strip_prefix(tree)
            .ok()
            .and_then(|rel| rel.to_str())
            .map(str::to_owned)
        else {
            out.unreadable = out.unreadable.saturating_add(1);
            continue;
        };
        if rel == ".git" || rel.ends_with("/.git") {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            out.unreadable = out.unreadable.saturating_add(1);
            continue;
        };
        let dir_form = format!("{rel}/");
        if ignored.contains(&rel) || ignored.contains(&dir_form) {
            let n = if kind.is_dir() { count_under(&path) } else { 1 };
            out.ignored = out.ignored.saturating_add(n);
        } else if kind.is_dir() {
            visit(tree, &path, ignored, out);
        } else if kind.is_file() {
            out.files.push(rel);
        } else {
            // A link or a device: not read, and said so.
            out.unreadable = out.unreadable.saturating_add(1);
        }
    }
}

/// The files under `root` (a path inside `tree`), sorted by path.
pub fn files(tree: &Path, root: &Path) -> Walked {
    let mut out = Walked::default();
    if root.is_file() {
        if let Some(rel) = root.strip_prefix(tree).ok().and_then(Path::to_str) {
            out.files.push(rel.to_owned());
        }
        return out;
    }
    visit(tree, root, &ignored_set(tree), &mut out);
    out.files.sort();
    out
}

/// Whether `path` matches `glob`: `*` and `?` stay inside one name, `**`
/// crosses directories.
pub fn glob_match(glob: &str, path: &str) -> bool {
    fn go(glob: &[u8], text: &[u8]) -> bool {
        match (glob.first(), text.first()) {
            (None, None) => true,
            (Some(b'*'), _) if glob.get(1) == Some(&b'*') => {
                let rest = glob.get(2..).unwrap_or(&[]);
                let rest = rest.strip_prefix(b"/").unwrap_or(rest);
                (0..=text.len()).any(|n| go(rest, text.get(n..).unwrap_or(&[])))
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
