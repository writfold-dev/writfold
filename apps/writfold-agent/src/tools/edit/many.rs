//! Replacements (#455, #535): `{"before": …, "after": …}` is one, and
//! `{"edits": [{"before": …, "after": …}, …]}` is several applied as one
//! all-or-nothing edit, in the order written, each to the bytes the earlier
//! ones left. Whether they apply is the proved
//! `native::splice::batch::apply_all`: every `before` occurs exactly once,
//! wholly within bytes this session read, and the file changes only if
//! every one applied. Tested here: the arguments, the refusal text and the
//! report.
use super::{Edit, digest, hex, publish};
use crate::tools::{failed, read, read::bound::guttered};
use writfold_core::native::splice::Balk;
use writfold_core::native::splice::batch::{Edited, Replace, apply_all};
use writfold_harness::claim::Claims;
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

/// The replacements a call asks for, or why it asks for none.
pub(super) fn replacements(args: &serde_json::Value) -> Result<Vec<Replace>, String> {
    let one = |value: &serde_json::Value| {
        let (before, after) = (value["before"].as_str()?, value["after"].as_str()?);
        Some(Replace {
            before: before.as_bytes().to_vec(),
            after: after.as_bytes().to_vec(),
        })
    };
    let shape = "edit needs {\"before\": …, \"after\": …}, {\"edits\": [{\"before\": …, \"after\": …}, …]} or {\"create\": …}";
    match (args.get("edits"), args.get("before")) {
        (Some(list), None) => {
            let list = list.as_array().ok_or(shape)?;
            list.iter()
                .map(one)
                .collect::<Option<Vec<_>>>()
                .ok_or(shape.into())
        }
        (None, Some(_)) => one(args).map(|one| vec![one]).ok_or(shape.into()),
        _ => Err(shape.into()),
    }
}

/// The line numbers (1-based) where `needle` starts in `text`.
pub(super) fn lines_of(text: &[u8], needle: &[u8]) -> Vec<usize> {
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

/// Why the kernel refused, with the step that would meet it. `at` is the
/// replacement it stopped at, of `list`.
fn refusal(balk: Balk, path: &str, text: &[u8], list: &[Replace], at: usize) -> String {
    let before = list.get(at).map_or(&[][..], |edit| &edit.before);
    let which = if list.len() > 1 {
        format!("edit {} of {}: ", at.saturating_add(1), list.len())
    } else {
        String::new()
    };
    match balk {
        Balk::Unread => format!("refused: this session has not read {path}; next: read {path}"),
        Balk::Stale => {
            format!("refused: {path} changed since this session read it; next: read {path}")
        }
        Balk::Nothing => "error: `edits` is empty; list the replacements".into(),
        Balk::Empty => {
            format!("error: {which}`before` is empty; quote the exact text to replace")
        }
        Balk::Size => format!("error: {which}the result would be too large"),
        // The numbers `read` shows are not the file's: they are not stripped
        // here, the model quotes the lines again (#968).
        Balk::Absent if std::str::from_utf8(before).is_ok_and(guttered) => format!(
            "error: {which}`before` has the line numbers `read` shows, which are not in {path}; nothing was changed; next: quote the same lines without the number and `│` at the start of each"
        ),
        Balk::Absent => format!(
            "error: {which}`before` occurs 0 times in {path}; nothing was changed; next: read {path} and quote it exactly"
        ),
        // Past the first, the bytes it was judged against are the ones the
        // earlier replacements left, which the kernel does not return.
        Balk::Ambiguous if at > 0 => format!(
            "error: {which}`before` occurs more than once in {path} as the edits before it leave it; nothing was changed; quote more of it so it occurs once"
        ),
        Balk::Ambiguous => {
            let found: Vec<String> = lines_of(text, before)
                .iter()
                .map(usize::to_string)
                .collect();
            format!(
                "error: {which}`before` occurs {} times in {path} (lines {}); nothing was changed; quote more of it so it occurs once",
                found.len(),
                found.join(", ")
            )
        }
        Balk::Outside => {
            let first = lines_of(text, before).first().copied();
            let last = first.map(|line| {
                let rows = before.iter().filter(|b| **b == b'\n').count();
                line.saturating_add(rows)
            });
            let next = match (first, last) {
                (Some(a), Some(b)) => format!("read {path} L{a}-L{b}"),
                _ => format!("read {path}"),
            };
            format!(
                "refused: {which}`before` is not wholly within lines this session read of {path}; nothing was changed; next: {next}"
            )
        }
    }
}

/// A file no read gives sight of is changed with `run`; reading it again
/// would not help.
fn too_long(path: &str, most: u64) -> String {
    let mib = most >> 20;
    format!(
        "refused: {path} is larger than the {mib} MiB `read` takes in, so no read gives `edit` sight of it; nothing was changed; next: `run` with `sed -n 'A,Bp'` or `tail -n N` to see the lines, and `sed -i` to change them"
    )
}

/// Where `needle` first starts in `text`.
fn position(text: &[u8], needle: &[u8]) -> Option<usize> {
    (!needle.is_empty())
        .then(|| {
            text.windows(needle.len())
                .position(|window| window == needle)
        })
        .flatten()
}

/// What an applied `list` did.
fn places(list: &[Replace]) -> Did {
    Did::Edited {
        places: u64::try_from(list.len()).unwrap_or(u64::MAX),
    }
}

/// The result the model gets: where, what changed and the digests before
/// and after. The replacements are replayed on the old bytes to name each
/// one's line; the kernel has already said each occurs once.
fn report(subject: &str, text: &[u8], list: &[Replace], was: &[u8], now: &[u8]) -> (String, usize) {
    let mut current = text.to_vec();
    let mut body = String::new();
    let mut first = 1;
    for (n, edit) in list.iter().enumerate() {
        let at = position(&current, &edit.before).unwrap_or(0);
        let line = lines_of(&current, &edit.before)
            .first()
            .copied()
            .unwrap_or(1);
        if n == 0 {
            first = line;
        }
        if list.len() > 1 {
            body.push_str(&format!("edit {} at line {line}\n", n.saturating_add(1)));
        }
        let (before, after) = (
            String::from_utf8_lossy(&edit.before),
            String::from_utf8_lossy(&edit.after),
        );
        body.extend(before.lines().map(|row| format!("- {row}\n")));
        body.extend(after.lines().map(|row| format!("+ {row}\n")));
        current.splice(
            at..at.saturating_add(edit.before.len()),
            edit.after.iter().copied(),
        );
    }
    let head = if list.len() == 1 {
        format!("edited {subject} at line {first}\n")
    } else {
        format!("{} in {subject}, all applied\n", places(list).words())
    };
    (
        format!("{head}{body}sha256 {} -> {}\n", hex(was), hex(now)),
        first,
    )
}

impl Edit {
    /// Apply `list` to the file as one all-or-nothing edit.
    pub(super) fn replace(&self, call: &Call, claims: &Claims<'_>, list: &[Replace]) -> Outcome {
        let target = match self.file(call, claims, &call.subject) {
            Ok(target) => target,
            Err(why) => return failed(why),
        };
        let lands = target.lands();
        let file = target.file;
        let text = match crate::tools::bytes_of(&target.from) {
            Ok(text) => text,
            Err(why) => return failed(format!("{}: {why}", call.subject)),
        };
        let now = digest(&text);
        let known = self.seen.read(call.agent, &file);
        let generation = self.seen.generation(&file);
        let unread = vec![0; text.len()];
        let (flags, seen, seen_generation) = match &known {
            Some(known) => (
                &known.flags,
                Some(known.digest.as_slice()),
                known.generation,
            ),
            None => (&unread, None, 0),
        };
        let (bytes, flags) =
            match apply_all(&text, flags, list, seen, seen_generation, &now, generation) {
                Edited::Applied(bytes, flags) => (bytes, flags),
                Edited::Refused(balk, at) => {
                    let most = match target._held {
                        Some(_) => read::BEYOND_MOST,
                        None => read::MOST,
                    };
                    let unsighted = matches!(balk, Balk::Unread | Balk::Stale);
                    return failed(match unsighted && text.len() as u64 > most {
                        true => too_long(&call.subject, most),
                        false => refusal(balk, &call.subject, &text, list, at),
                    });
                }
            };
        let claimed = match claims.path(Act::Write, &lands) {
            Ok(claimed) => claimed,
            Err(why) => return failed(why),
        };
        if let Err(why) = publish(&claimed, call.id.0, &target.io, &bytes, &now) {
            return failed(format!("{}: not edited: {why}", call.subject));
        }
        let new = digest(&bytes);
        self.seen.wrote(call.agent, &file, new.clone(), flags);
        let (diff, line) = report(&call.subject, &text, list, &now, &new);
        Outcome {
            did: vec![places(list)],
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
