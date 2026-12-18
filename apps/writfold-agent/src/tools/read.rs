//! `read PATH [La-Lb]`: lines of a file in the work tree (#468). The reply
//! is the exact byte slice of the selected lines; what the result may
//! claim is the proved `native::receipt::cover` over the proved `extent`,
//! so a reply that is not exactly those bytes (a file that is not UTF-8,
//! for one) covers `unknown`, never a part or the whole, and a range never
//! claims the whole file. The trailer's `left=` counts lines.
//!
//! A range that cannot be read as one (`9-5`, `L0`, words) or that starts
//! after the file's last line is refused with a `next:` line: it is never
//! quietly read as the whole file, and a result never cites a line the
//! file does not have. A file Git ignores or does not track is pinned
//! `@worktree`, never at a commit that does not hold it.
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

/// The commit a clean, tracked file is read at, else `worktree`. The path
/// is taken literally (no pathspec magic), and an ignored file is listed,
/// so only a file the commit holds at these bytes is pinned to it.
fn pinned_at(tree: &Path, path: &str) -> String {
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

/// Why a range cannot be read from a file of `total` lines, with the step
/// that would: a range that is not one, or one that starts after the end.
fn misfit(path: &str, args: &str, total: u64) -> Option<String> {
    if args.trim().is_empty() {
        return None;
    }
    let whole = if total == 0 {
        format!("read {path}")
    } else {
        format!("read {path} L1-L{total}")
    };
    match range(args) {
        None => Some(format!(
            "refused: {:?} is not a line range (L5-L9, 5-9 or L5); next: {whole}",
            args.trim()
        )),
        Some((first, _)) if first > total => Some(format!(
            "refused: {path} has {total} lines and the range starts at line {first}; next: {whole}"
        )),
        Some(_) => None,
    }
}

/// The selected lines of `bytes`: their byte range and their line counts.
/// No range selects every line.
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
        let total = u64::try_from(starts(&bytes).len()).unwrap_or(u64::MAX);
        if let Some(why) = misfit(&call.subject, &call.args, total) {
            return failed(why);
        }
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
    fn a_range_that_is_not_one_or_starts_past_the_end_is_refused_with_a_next_step() {
        assert_eq!(misfit("a.rs", "", 3), None);
        assert_eq!(misfit("a.rs", "L2-L9", 3), None);
        assert_eq!(misfit("a.rs", "L3", 3), None);
        for bad in ["9-5", "L0", "lines 2 to 3", "-"] {
            let why = misfit("a.rs", bad, 3).unwrap_or_default();
            assert!(why.contains("is not a line range"), "{bad}: {why}");
            assert!(why.ends_with("next: read a.rs L1-L3"), "{bad}: {why}");
        }
        let past = misfit("a.rs", "L4-L8", 3).unwrap_or_default();
        assert!(past.contains("has 3 lines"), "{past}");
        assert!(past.ends_with("next: read a.rs L1-L3"), "{past}");
        let empty = misfit("e.rs", "L1", 0).unwrap_or_default();
        assert!(empty.ends_with("next: read e.rs"), "{empty}");
    }

    #[test]
    fn only_a_clean_tracked_file_is_pinned_to_the_commit() -> Result<(), String> {
        let tree = std::env::temp_dir().join(format!("writfold-read-pin-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&tree));
        std::fs::create_dir_all(&tree).map_err(|e| e.to_string())?;
        let git = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&tree)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(args)
                .output()
                .map_err(|e| e.to_string())
                .and_then(|out| {
                    (out.status.success())
                        .then_some(())
                        .ok_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned())
                })
        };
        let put = |name: &str, text: &str| {
            std::fs::write(tree.join(name), text).map_err(|e| e.to_string())
        };
        git(&["init", "-q"])?;
        put(".gitignore", "secret\n")?;
        put("a.rs", "a\n")?;
        git(&["add", "-A"])?;
        git(&["commit", "-q", "-m", "fixture"])?;
        put("secret", "s\n")?;
        put("new.rs", "n\n")?;
        put("*.rs", "glob\n")?;
        assert_ne!(pinned_at(&tree, "a.rs"), "worktree");
        // Ignored, untracked, and a name that is a pattern: none is in the commit.
        assert_eq!(pinned_at(&tree, "secret"), "worktree");
        assert_eq!(pinned_at(&tree, "new.rs"), "worktree");
        assert_eq!(pinned_at(&tree, "*.rs"), "worktree");
        put("a.rs", "changed\n")?;
        assert_eq!(pinned_at(&tree, "a.rs"), "worktree");
        drop(std::fs::remove_dir_all(&tree));
        Ok(())
    }

    #[test]
    fn the_selected_bytes_are_exactly_the_lines() {
        let (wanted, lines) = select(b"one\ntwo\nthree\n", "L2-L9");
        assert_eq!((wanted.begin, wanted.end), (4, 14));
        assert_eq!((lines.first, lines.returned, lines.total), (2, 2, 3));
    }
}
