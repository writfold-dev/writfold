//! `read PATH [La-Lb]`: lines of a file in the work tree (#468), or of a
//! retained result, `read result:<call> [La-Lb]` (#534). The reply is the
//! exact byte slice of the selected lines; what the result may claim is the
//! proved `native::receipt::cover` over the proved `extent`, so a reply
//! that is not exactly those bytes (a file that is not UTF-8, for one)
//! covers `unknown`, never a part or the whole, and a range never claims
//! the whole file. The trailer's `left=` counts lines.
//!
//! A read is bounded ([`bound`]): with no range, 2,000 lines or 256 KiB, as
//! `partial` with the `next:` window; a range may ask for more up to a hard
//! limit and is refused past it; a line is never cut. A range that cannot
//! be read as one (`9-5`, `L0`, words) or that starts after the file's last
//! line is refused with a `next:` line: it is never quietly read as the
//! whole file, and a result never cites a line the file does not have. A
//! directory is refused with the search that lists it. A file Git ignores
//! or does not track is pinned `@worktree`, never at a commit that does
//! not hold it.
mod bound;
#[cfg(test)]
mod tests;

use super::failed;
use super::retain::{Retained, call_of};
use std::path::{Path, PathBuf};
use std::process::Command;
use writfold_core::extent::Lines;
use writfold_core::native::receipt::{Cover, cover};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

pub struct Read {
    pub tree: PathBuf,
    /// What the session has read, for `edit` (#455).
    pub seen: crate::seen::Seen,
    /// What tools cut and the session kept (#534).
    pub retained: Retained,
    /// What Git said of the work tree, once per tree state (#532).
    pub pins: Pins,
}

/// What Git says of a work tree: the commit and every path that is not a
/// clean tracked file. Asked once per tree state, not twice per read: the
/// answer is dropped whenever the session writes.
#[derive(Clone, Debug, Default)]
pub struct Pins {
    held: std::rc::Rc<std::cell::RefCell<Option<Snapshot>>>,
    /// How many times Git was asked.
    asked: std::rc::Rc<std::cell::Cell<u64>>,
}

#[derive(Debug)]
struct Snapshot {
    /// How many writes the session had made when Git was asked.
    writes: u64,
    head: String,
    /// The tree's place in its repository, with a trailing slash.
    prefix: String,
    /// Paths (repository-relative) that are changed, untracked or ignored;
    /// a directory ends in a slash and covers everything below it.
    unclean: Vec<String>,
}

impl Pins {
    /// How many times Git was asked: one per tree state.
    #[cfg(test)]
    pub fn asked(&self) -> u64 {
        self.asked.get()
    }

    /// The commit `path` (relative to the tree) is pinned to, else
    /// `worktree`; the same answer as [`pinned_at`], from one Git query per
    /// tree state.
    pub fn at(&self, tree: &Path, path: &str, writes: u64) -> String {
        let Ok(mut held) = self.held.try_borrow_mut() else {
            return pinned_at(tree, path);
        };
        if held.as_ref().is_none_or(|known| known.writes != writes) {
            self.asked.set(self.asked.get().saturating_add(1));
            *held = snapshot(tree, writes);
        }
        let Some(known) = held.as_ref() else {
            return "worktree".to_owned();
        };
        let Some(relative) = clean_path(path) else {
            return pinned_at(tree, path);
        };
        let whole = format!("{}{relative}", known.prefix);
        let unclean = known.unclean.iter().any(|entry| {
            *entry == whole || (entry.ends_with('/') && whole.starts_with(entry.as_str()))
        });
        if unclean || known.head.is_empty() {
            "worktree".to_owned()
        } else {
            known.head.clone()
        }
    }
}

/// `path` without `.` parts, or none if it climbs out (`..`) or is absolute.
fn clean_path(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            other => parts.push(other),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn snapshot(tree: &Path, writes: u64) -> Option<Snapshot> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("--literal-pathspecs")
            .arg("-C")
            .arg(tree)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| out.stdout)
    };
    let head = git(&["rev-parse", "--show-prefix", "--short", "HEAD"])?;
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.lines();
    let prefix = lines.next().unwrap_or("").to_owned();
    let head = lines.next().unwrap_or("").trim().to_owned();
    let status = git(&["status", "--porcelain=v1", "-z", "--ignored"])?;
    let mut unclean = Vec::new();
    let mut fields = status.split(|byte| *byte == 0);
    while let Some(entry) = fields.next() {
        let text = String::from_utf8_lossy(entry);
        if text.len() < 4 {
            continue;
        }
        let (Some(code), Some(path)) = (text.get(..3), text.get(3..)) else {
            continue;
        };
        unclean.push(path.to_owned());
        // A rename or copy is followed by the path it came from.
        let moved = code.bytes().take(2).any(|b| b == b'R' || b == b'C');
        if moved && let Some(from) = fields.next() {
            unclean.push(String::from_utf8_lossy(from).into_owned());
        }
    }
    Some(Snapshot {
        writes,
        head,
        prefix,
        unclean,
    })
}

/// The commit a clean, tracked file is read at, else `worktree`. The path
/// is taken literally (no pathspec magic), and an ignored file is listed,
/// so only a file the commit holds at these bytes is pinned to it.
pub(super) fn pinned_at(tree: &Path, path: &str) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("--literal-pathspecs")
            .arg("-C")
            .arg(tree)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    match (
        git(&["rev-parse", "--short", "HEAD"]),
        git(&["status", "--porcelain", "--ignored", "--", path]),
    ) {
        (Some(head), Some(changes)) if changes.is_empty() && !head.is_empty() => head,
        _ => "worktree".to_owned(),
    }
}

/// The harness's coverage for the kernel's answer; `left=` counts lines.
fn coverage(cover: Cover, lines: Lines) -> Coverage {
    match cover {
        Cover::Whole => Coverage::Whole,
        Cover::Partial(_) => Coverage::Partial {
            left: lines.total.saturating_sub(lines.returned),
        },
        Cover::Unknown => Coverage::Unknown,
    }
}

/// What a call reads: a file of the work tree (with its resolved path) or
/// a retained result.
struct Loaded {
    bytes: Vec<u8>,
    file: Option<PathBuf>,
}

impl Read {
    fn load(&self, call: &Call) -> Result<Loaded, String> {
        if let Some(id) = call_of(&call.subject) {
            return (self.retained.get(id).map(|bytes| Loaded { bytes, file: None })).ok_or_else(
                || {
                    format!(
                        "refused: {} is not retained: only output a tool cut in this session is kept; next: run the command again with its output sent to a file",
                        call.subject
                    )
                },
            );
        }
        let file = self.tree.join(&call.subject);
        let inside = std::fs::canonicalize(&file)
            .ok()
            .zip(std::fs::canonicalize(&self.tree).ok())
            .is_some_and(|(file, tree)| file.starts_with(tree));
        if !inside {
            return Err(format!("{} is not a file in the work tree", call.subject));
        }
        if file.is_dir() {
            let dir = call.subject.trim_end_matches('/');
            return Err(format!(
                "refused: {} is a directory; next: search --paths {dir}/*",
                call.subject
            ));
        }
        let bytes = std::fs::read(&file).map_err(|why| format!("{}: {why}", call.subject))?;
        Ok(Loaded {
            bytes,
            file: std::fs::canonicalize(&file).ok(),
        })
    }
}

impl Tool for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let Loaded { bytes, file } = match self.load(call) {
            Ok(loaded) => loaded,
            Err(why) => return failed(why),
        };
        let total = u64::try_from(bound::starts(&bytes).len()).unwrap_or(u64::MAX);
        if let Some(why) = bound::misfit(&call.subject, &call.args, total) {
            return failed(why);
        }
        let (wanted, lines) = match bound::select(&bytes, &call.subject, &call.args) {
            Ok(selected) => selected,
            Err(why) => return failed(why),
        };
        let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
        let mut text = String::from_utf8_lossy(slice).into_owned();
        // The reply is the text the model gets; the kernel compares it with
        // the selected bytes, so a lossy decoding is a gap.
        let covered = cover(&bytes, wanted, Some(wanted), bytes.len(), text.as_bytes());
        let last = lines
            .first
            .saturating_add(lines.returned)
            .saturating_sub(1)
            .max(lines.first);
        let source = match &file {
            Some(_) => format!(
                "{}@{}#L{}-L{last}",
                call.subject,
                self.pins.at(&self.tree, &call.subject, self.seen.writes()),
                lines.first
            ),
            None => format!("{}#L{}-L{last}", call.subject, lines.first),
        };
        // Only a read that covers what it claims is something the model saw.
        if covered != Cover::Unknown
            && let Some(canonical) = file
        {
            (self.seen).returned(
                call.id,
                call.agent,
                &canonical,
                crate::seen::digest(&bytes),
                bytes.len(),
                wanted.begin..wanted.end,
            );
        }
        if call.args.trim().is_empty()
            && matches!(covered, Cover::Partial(_))
            && let Some(step) = bound::next(&call.subject, lines)
        {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&step);
            text.push('\n');
        }
        Outcome {
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(source),
                coverage: coverage(covered, lines),
                lines: Some(lines),
            },
        }
    }
}
