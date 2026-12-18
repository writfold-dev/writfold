//! `read PATH [La-Lb]`: lines of a file in the work tree (#468). The reply
//! is the exact byte slice of the selected lines; what the result may
//! claim is the proved `native::receipt::cover` over the proved `extent`,
//! so a reply that is not exactly those bytes (a file that is not UTF-8,
//! for one) covers `unknown`, never a part or the whole, and a range never
//! claims the whole file. The trailer's `left=` counts lines.
use super::failed;
use std::path::{Path, PathBuf};
use std::process::Command;
use writfold_core::extent::Lines;
use writfold_core::native::read::{Range, Stop};
use writfold_core::native::receipt::{Cover, cover};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

pub struct Read {
    pub tree: PathBuf,
    /// What the session has read, for `edit` (#455).
    pub seen: crate::seen::Seen,
}

/// `L5-L9`, `5-9` or `L5`: the first line and how many, 1-based.
pub fn range(args: &str) -> Option<(u64, u64)> {
    let args = args.trim();
    if args.is_empty() {
        return None;
    }
    let number = |text: &str| text.trim().trim_start_matches('L').parse::<u64>().ok();
    let (first, last) = match args.split_once('-') {
        Some((a, b)) => (number(a)?, number(b)?),
        None => (number(args)?, number(args)?),
    };
    (first >= 1 && last >= first).then(|| (first, last.saturating_sub(first).saturating_add(1)))
}

/// The byte offset each line starts at, and the file's size as the end.
fn starts(bytes: &[u8]) -> Vec<usize> {
    let mut out = vec![0];
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' && at.saturating_add(1) < bytes.len() {
            out.push(at.saturating_add(1));
        }
    }
    if bytes.is_empty() {
        out.clear();
    }
    out
}

/// The commit a clean file is read at, else `worktree`.
fn pinned_at(tree: &Path, path: &str) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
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
        git(&["status", "--porcelain", "--", path]),
    ) {
        (Some(head), Some(changes)) if changes.is_empty() && !head.is_empty() => head,
        _ => "worktree".to_owned(),
    }
}

/// The selected lines of `bytes`: their byte range and their line counts.
fn select(bytes: &[u8], args: &str) -> (Range, Lines) {
    let lines = starts(bytes);
    let total = u64::try_from(lines.len()).unwrap_or(u64::MAX);
    let (first, wanted) = range(args).unwrap_or((1, total.max(1)));
    let index = |line: u64| usize::try_from(line.saturating_sub(1)).unwrap_or(usize::MAX);
    let begin = lines.get(index(first)).copied().unwrap_or(bytes.len());
    let after = first.saturating_add(wanted);
    let end = lines.get(index(after)).copied().unwrap_or(bytes.len());
    let returned = total.saturating_sub(first.saturating_sub(1)).min(wanted);
    let stop = if end == bytes.len() {
        Stop::Eof
    } else {
        Stop::Lines
    };
    (
        Range { begin, end, stop },
        Lines {
            first,
            returned,
            total,
        },
    )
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

impl Tool for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let file = self.tree.join(&call.subject);
        let inside = std::fs::canonicalize(&file)
            .ok()
            .zip(std::fs::canonicalize(&self.tree).ok())
            .is_some_and(|(file, tree)| file.starts_with(tree));
        if !inside {
            return failed(format!("{} is not a file in the work tree", call.subject));
        }
        let bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(why) => return failed(format!("{}: {why}", call.subject)),
        };
        let (wanted, lines) = select(&bytes, &call.args);
        let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
        let text = String::from_utf8_lossy(slice).into_owned();
        // The reply is the text the model gets; the kernel compares it with
        // the selected bytes, so a lossy decoding is a gap.
        let covered = cover(&bytes, wanted, Some(wanted), bytes.len(), text.as_bytes());
        let last = lines
            .first
            .saturating_add(lines.returned)
            .saturating_sub(1)
            .max(lines.first);
        let at = pinned_at(&self.tree, &call.subject);
        // Only a read that covers what it claims is something the model saw.
        if covered != Cover::Unknown
            && let Ok(canonical) = std::fs::canonicalize(&file)
        {
            (self.seen).returned(call.id, &canonical, crate::seen::digest(&bytes));
        }
        Outcome {
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("{}@{at}#L{}-L{last}", call.subject, lines.first)),
                coverage: coverage(covered, lines),
                lines: Some(lines),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_one_based_and_ordered() {
        assert_eq!(range("L5-L9"), Some((5, 5)));
        assert_eq!(range("5-9"), Some((5, 5)));
        assert_eq!(range("L3"), Some((3, 1)));
        assert_eq!(range("9-5"), None);
        assert_eq!(range("0-2"), None);
        assert_eq!(range(""), None);
    }

    fn claim(bytes: &[u8], args: &str) -> Coverage {
        let (wanted, lines) = select(bytes, args);
        let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
        let text = String::from_utf8_lossy(slice).into_owned();
        coverage(
            cover(bytes, wanted, Some(wanted), bytes.len(), text.as_bytes()),
            lines,
        )
    }

    #[test]
    fn a_range_never_claims_the_whole_file_and_a_gap_stays_a_gap() {
        let file = b"a\nb\nc\n";
        assert_eq!(claim(file, ""), Coverage::Whole);
        assert_eq!(claim(file, "L1-L3"), Coverage::Whole);
        assert_eq!(claim(file, "L2-L3"), Coverage::Partial { left: 1 });
        assert_eq!(claim(file, "L1-L2"), Coverage::Partial { left: 1 });
        assert_eq!(claim(b"a\nb", "L2"), Coverage::Partial { left: 1 });
        assert_eq!(claim(b"", ""), Coverage::Whole);
        // Not UTF-8: the reply the model gets is not those bytes.
        assert_eq!(claim(b"a\n\xff\n", ""), Coverage::Unknown);
    }

    #[test]
    fn the_selected_bytes_are_exactly_the_lines() {
        let (wanted, lines) = select(b"one\ntwo\nthree\n", "L2-L9");
        assert_eq!((wanted.begin, wanted.end), (4, 14));
        assert_eq!((lines.first, lines.returned, lines.total), (2, 2, 3));
    }
}
