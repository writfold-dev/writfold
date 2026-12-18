//! `edit PATH` with `{"before": …, "after": …}` (#455): one exact, unique
//! replacement in a file of the work tree. Whether it applies is the proved
//! `native::splice::apply`: `before` must occur exactly once, the session
//! must have a recorded read of the file at its present bytes and write
//! generation, and nothing outside the occurrence moves.
//!
//! A reserved place (`.git` at any depth, `.writfold/`, the KB) is never
//! edited: the proved `native::run::attribute` calls any change there a
//! violation, so the edit asks it before writing instead of after. Policy
//! and Git's own configuration cannot be rewritten through `edit`.
//!
//! The host's part, tested: the new bytes go to a temporary file beside the
//! target, synced, then renamed over it after the target's digest is
//! checked once more. That check narrows the window for a writer outside
//! the harness and cannot close it (`spec/HarnessEdit.tla`, `WindowLoss`),
//! so the work tree must have one writer: this session.
use super::{failed, landed};
use crate::seen::{Seen, digest};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_core::native::run::{Attribution, attribute};
use writfold_core::native::splice::{Balk, Splice, apply};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

pub struct Edit {
    pub tree: PathBuf,
    /// The KB's root: reserved, like `.git` and `.writfold/`.
    pub kb: PathBuf,
    pub seen: Seen,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The line numbers (1-based) where `needle` starts in `text`.
fn lines_of(text: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for at in 0..text.len() {
        if text.get(at..).is_some_and(|rest| rest.starts_with(needle)) {
            let line = text
                .get(..at)
                .map_or(0, |head| head.iter().filter(|b| **b == b'\n').count());
            out.push(line.saturating_add(1));
        }
    }
    out
}

/// Why the kernel refused, with the step that would meet it.
fn refusal(balk: Balk, path: &str, text: &[u8], before: &[u8]) -> String {
    match balk {
        Balk::Unread => format!("refused: this session has not read {path}; next: read {path}"),
        Balk::Stale => {
            format!("refused: {path} changed since this session read it; next: read {path}")
        }
        Balk::Empty => "refused: `before` is empty; quote the exact text to replace".into(),
        Balk::Size => "refused: the result would be too large".into(),
        Balk::Absent => format!(
            "refused: `before` occurs 0 times in {path}; next: read {path} and quote it exactly"
        ),
        Balk::Ambiguous => {
            let at: Vec<String> = lines_of(text, before)
                .iter()
                .map(usize::to_string)
                .collect();
            format!(
                "refused: `before` occurs {} times in {path} (lines {}); quote more of it so it occurs once",
                at.len(),
                at.join(", ")
            )
        }
    }
}

/// Write `bytes` beside `file`, sync, check the target is still `was`,
/// then rename over it.
fn publish(file: &Path, bytes: &[u8], was: &[u8]) -> Result<(), String> {
    let dir = file.parent().ok_or("no parent directory")?;
    let name = file.file_name().ok_or("no file name")?.to_string_lossy();
    let temp = dir.join(format!(".{name}.writfold-edit-{}", std::process::id()));
    let written = (|| {
        // A new file only: a name that already exists (a link, say) is
        // never followed or truncated.
        let mut out = std::fs::File::create_new(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        std::fs::set_permissions(&temp, std::fs::metadata(file)?.permissions())
    })();
    if let Err(why) = written {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; the write error is reported"
        )]
        let _ = std::fs::remove_file(&temp);
        return Err(why.to_string());
    }
    let now = std::fs::read(file).map_err(|why| why.to_string())?;
    if digest(&now) != was {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; the conflict is reported"
        )]
        let _ = std::fs::remove_file(&temp);
        return Err(
            "the file changed while the edit was being written; nothing was replaced".into(),
        );
    }
    std::fs::rename(&temp, file).map_err(|why| why.to_string())?;
    std::fs::File::open(dir)
        .and_then(|dir| dir.sync_all())
        .map_err(|why| why.to_string())
}

/// The result the model gets: where, what changed and the digests before
/// and after.
fn report(
    subject: &str,
    text: &[u8],
    before: &str,
    after: &str,
    was: &[u8],
    now: &[u8],
) -> (String, usize) {
    let line = lines_of(text, before.as_bytes())
        .first()
        .copied()
        .unwrap_or(1);
    let mut diff = format!("edited {subject} at line {line}\n");
    diff.extend(before.lines().map(|row| format!("- {row}\n")));
    diff.extend(after.lines().map(|row| format!("+ {row}\n")));
    diff.push_str(&format!("sha256 {} -> {}\n", hex(was), hex(now)));
    (diff, line)
}

impl Edit {
    fn file(&self, subject: &str) -> Result<PathBuf, String> {
        let file = std::fs::canonicalize(self.tree.join(subject))
            .map_err(|why| format!("{subject}: {why}"))?;
        let tree = std::fs::canonicalize(&self.tree).map_err(|why| why.to_string())?;
        let regular = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file());
        let Some(inside) = file.strip_prefix(&tree).ok().filter(|_| regular) else {
            return Err(format!("{subject} is not a file in the work tree"));
        };
        let kb = std::fs::canonicalize(&self.kb).unwrap_or_else(|_| self.kb.clone());
        // What the kernel would call this write once made.
        if attribute(&[landed(inside, &tree, &kb)], true, true) == Attribution::Violation {
            return Err(format!(
                "refused: {subject} is in a reserved place (.git, .writfold/ or the KB) that no tool writes; policy and KB records change through `kb` verbs or a person"
            ));
        }
        Ok(file)
    }
}

impl Tool for Edit {
    fn name(&self) -> &'static str {
        "edit"
    }

    fn kind(&self) -> Kind {
        Kind::Write
    }

    fn run(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let done = self.apply(call);
        if done.status == Status::Ok {
            let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
            let line = (done.receipt.source.as_deref())
                .and_then(|source| source.rsplit_once("#L"))
                .and_then(|(_, line)| line.parse::<usize>().ok())
                .unwrap_or(1);
            let (before, after) = (args["before"].as_str(), args["after"].as_str());
            for row in numbered(before.unwrap_or_default(), after.unwrap_or_default(), line) {
                progress(&row);
            }
        } else {
            progress(&done.text);
        }
        done
    }
}

/// The replacement as the operator sees it: each row with its line number
/// and its sign, `92 - old` then `92 + new`. The renderer counts nothing.
fn numbered(before: &str, after: &str, line: usize) -> Vec<String> {
    let rows = |text: &str, sign: &str| -> Vec<String> {
        (text.lines().enumerate())
            .map(|(at, row)| format!("{} {sign} {row}", line.saturating_add(at)))
            .collect()
    };
    let mut out = rows(before, "-");
    out.extend(rows(after, "+"));
    out
}

impl Edit {
    fn apply(&self, call: &Call) -> Outcome {
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
        let (Some(before), Some(after)) = (args["before"].as_str(), args["after"].as_str()) else {
            return failed("edit needs {\"before\": …, \"after\": …}".into());
        };
        let file = match self.file(&call.subject) {
            Ok(file) => file,
            Err(why) => return failed(why),
        };
        let text = match std::fs::read(&file) {
            Ok(text) => text,
            Err(why) => return failed(format!("{}: {why}", call.subject)),
        };
        let now = digest(&text);
        let seen = self.seen.read(&file);
        let generation = self.seen.generation(&file);
        let (seen_digest, seen_generation) = match &seen {
            Some((digest, generation)) => (Some(digest.as_slice()), *generation),
            None => (None, 0),
        };
        let edited = apply(
            &text,
            before.as_bytes(),
            after.as_bytes(),
            seen_digest,
            seen_generation,
            &now,
            generation,
        );
        let bytes = match edited {
            Splice::Applied(bytes) => bytes,
            Splice::Refused(balk) => {
                return failed(refusal(balk, &call.subject, &text, before.as_bytes()));
            }
        };
        if let Err(why) = publish(&file, &bytes, &now) {
            return failed(format!("{}: not edited: {why}", call.subject));
        }
        let new = digest(&bytes);
        self.seen.wrote(&file, new.clone());
        let (diff, line) = report(&call.subject, &text, before, after, &now, &new);
        Outcome {
            status: Status::Ok,
            text: diff,
            receipt: Receipt {
                record: None,
                source: Some(format!("{}@worktree#L{line}", call.subject)),
                coverage: Coverage::Unknown,
                lines: None,
            },
        }
    }
}

#[cfg(test)]
mod tests;
