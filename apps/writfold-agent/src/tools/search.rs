//! `search PATTERN` (#533): bounded text search of the work tree, and
//! `search --paths GLOB` for path names, with a result that says what was
//! searched and what was not. In process, no subprocess; deterministic:
//! files in sorted path order and matches in file order, so one tree gives
//! one result. Literal by default, `{"regex": true}` for a regular
//! expression. Whether the result is complete is the proved
//! `native::receipt::search_cover` over the counts below (a file skipped
//! for any reason, or a match cut, makes it partial), and a search never
//! witnesses `saw:` or licenses an `edit` (`search_saw`): it records no
//! read and touches nothing `edit` consults. Tested-only: walking,
//! matching, the ignore rules ([`walk`]).
#[cfg(test)]
mod tests;
mod walk;

use super::failed;
use super::read::pinned_at;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use writfold_core::native::receipt::{Found, Skipped, search_cover};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

/// The most a search shows, and the default.
const HARD_LIMIT: u64 = 1000;
const DEFAULT_LIMIT: u64 = 100;
/// Files larger than this are counted as skipped, not read.
const MAX_FILE: u64 = 1024 * 1024;
/// A shown match line is cut for display past this many characters.
const SHOWN: usize = 240;

pub struct Search {
    pub tree: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    /// Esc reaches a search the way it reaches a command (#871).
    pub stops: Arc<super::run::stops::Stops>,
}

/// What the call asked for.
struct Asked {
    paths_only: bool,
    pattern: String,
    root: String,
    glob: Option<String>,
    limit: u64,
    offset: u64,
    regex: bool,
}

fn asked(call: &Call) -> Asked {
    let value: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
    let (paths_only, pattern) = match call.subject.strip_prefix("--paths ") {
        Some(glob) => (true, glob.trim().to_owned()),
        None => (false, call.subject.clone()),
    };
    Asked {
        paths_only,
        glob: paths_only
            .then(|| pattern.clone())
            .or_else(|| value["glob"].as_str().map(str::to_owned)),
        pattern,
        root: value["path"].as_str().unwrap_or(".").to_owned(),
        limit: value["limit"]
            .as_u64()
            .unwrap_or(DEFAULT_LIMIT)
            .clamp(1, HARD_LIMIT),
        offset: value["offset"].as_u64().unwrap_or(0),
        regex: value["regex"].as_bool().unwrap_or(false),
    }
}

/// How lines are matched.
enum Matcher {
    Literal(String),
    Regex(regex::Regex),
}

impl Matcher {
    /// Whether `text` could have a matching line: a literal with no
    /// newline in it matches a line only if the whole text contains it, which
    /// one fast scan answers. Anything else is left to the lines.
    fn may_hit(&self, text: &str) -> bool {
        match self {
            Self::Literal(needle) if !needle.contains('\n') && !needle.contains('\r') => {
                text.contains(needle.as_str())
            }
            _ => true,
        }
    }

    fn hit(&self, line: &str) -> bool {
        match self {
            Self::Literal(text) => line.contains(text.as_str()),
            Self::Regex(re) => re.is_match(line),
        }
    }
}

/// The text of a shown match, cut for display at a character boundary.
fn shown(line: &str) -> String {
    match line.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", line.get(..at).unwrap_or(line)),
        None => line.to_owned(),
    }
}

/// What one scan counted and kept.
#[derive(Default)]
struct Scan {
    searched: u64,
    skipped: [u64; 4],
    rows: Vec<String>,
    total: u64,
}

impl Search {
    /// Scan the files in sorted order, in chunks on several threads, and
    /// merge the chunks in order, so the result is the same as one thread's:
    /// the same rows, the same counts. A chunk keeps at most `last` matches,
    /// which is all the merged window can need.
    fn scan(
        &self,
        (tree, stop): (&Path, &AtomicBool),
        want: &Asked,
        matcher: &Matcher,
        files: &[String],
    ) -> Scan {
        let first = usize::try_from(want.offset).unwrap_or(usize::MAX);
        let last = usize::try_from(want.offset.saturating_add(want.limit)).unwrap_or(usize::MAX);
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        let size = files.len().div_ceil(threads).max(64);
        let parts: Vec<Scan> = std::thread::scope(|scope| {
            let jobs: Vec<_> = files
                .chunks(size)
                .map(|chunk| {
                    scope.spawn(move || self.scan_chunk((tree, stop), matcher, chunk, last))
                })
                .collect();
            jobs.into_iter().filter_map(|job| job.join().ok()).collect()
        });
        let mut out = Scan::default();
        let mut hits: Vec<String> = Vec::new();
        for part in parts {
            out.searched = out.searched.saturating_add(part.searched);
            for (sum, n) in out.skipped.iter_mut().zip(part.skipped) {
                *sum = sum.saturating_add(n);
            }
            out.total = out.total.saturating_add(part.total);
            if hits.len() < last {
                hits.extend(part.rows);
            }
        }
        out.rows = hits
            .into_iter()
            .skip(first)
            .take(last.saturating_sub(first))
            .collect();
        out
    }

    fn scan_chunk(
        &self,
        (tree, stop): (&Path, &AtomicBool),
        matcher: &Matcher,
        files: &[String],
        last: usize,
    ) -> Scan {
        let mut out = Scan::default();
        // One buffer for the chunk: a file is opened and read once, never
        // statted first, and never copied to be checked.
        let mut buffer: Vec<u8> = Vec::new();
        for rel in files {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            buffer.clear();
            let read = std::fs::File::open(tree.join(rel))
                .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut buffer));
            if read.is_err() {
                out.skipped[2] = out.skipped[2].saturating_add(1);
                continue;
            }
            if buffer.len() as u64 > MAX_FILE {
                out.skipped[0] = out.skipped[0].saturating_add(1);
                continue;
            }
            let Ok(text) = std::str::from_utf8(&buffer) else {
                out.skipped[1] = out.skipped[1].saturating_add(1);
                continue;
            };
            out.searched = out.searched.saturating_add(1);
            if !matcher.may_hit(text) {
                continue;
            }
            for (at, line) in text.lines().enumerate() {
                if matcher.hit(line) {
                    if out.rows.len() < last {
                        out.rows
                            .push(format!("{rel}#L{}: {}", at.saturating_add(1), shown(line)));
                    }
                    out.total = out.total.saturating_add(1);
                }
            }
        }
        out
    }
}

impl Tool for Search {
    fn name(&self) -> &'static str {
        "search"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let stop = self.stops.flag(call.id, call.agent);
        let outcome = self.search(call, &stop);
        self.stops.done(call.id);
        outcome
    }
}

impl Search {
    fn search(&self, call: &Call, stop: &AtomicBool) -> Outcome {
        let want = asked(call);
        let root = match self.trees.root(call.agent, &self.tree) {
            Ok(root) => root,
            Err(why) => return failed(why),
        };
        let Ok(tree) = std::fs::canonicalize(&root) else {
            return failed("the work tree cannot be resolved".into());
        };
        let root = std::fs::canonicalize(tree.join(&want.root)).ok();
        let Some(root) = root.filter(|root| root.starts_with(&tree)) else {
            return failed(format!(
                "refused: {} is not a path in the work tree; next: search --paths *",
                want.root
            ));
        };
        let matcher = match (want.paths_only, want.pattern.is_empty()) {
            (true, _) => Matcher::Literal(String::new()),
            (false, true) => {
                return failed("refused: search needs a pattern; next: search --paths *".into());
            }
            (false, false) if want.regex => match regex::Regex::new(&want.pattern) {
                Ok(re) => Matcher::Regex(re),
                Err(why) => {
                    return failed(format!(
                        "refused: {:?} is not a regular expression ({why}); next: search {:?}",
                        want.pattern, want.pattern
                    ));
                }
            },
            (false, false) => Matcher::Literal(want.pattern.clone()),
        };
        let bounds = walk::Bounds::standard(stop);
        let walked = walk::files(&tree, &root, want.glob.as_deref(), &bounds);
        let files: Vec<String> = walked
            .files
            .iter()
            .filter(|rel| {
                let glob = want.glob.as_deref();
                glob.is_none_or(|glob| walk::glob_match(glob, rel))
            })
            .cloned()
            .collect();
        let mut scan = if want.paths_only {
            let rows: Vec<String> = files.clone();
            Scan {
                searched: u64::try_from(rows.len()).unwrap_or(u64::MAX),
                total: u64::try_from(rows.len()).unwrap_or(u64::MAX),
                rows: rows
                    .into_iter()
                    .skip(usize::try_from(want.offset).unwrap_or(usize::MAX))
                    .take(usize::try_from(want.limit).unwrap_or(usize::MAX))
                    .collect(),
                skipped: [0; 4],
            }
        } else {
            self.scan((&tree, stop), &want, &matcher, &files)
        };
        scan.skipped[3] = walked.ignored;
        scan.skipped[2] = scan.skipped[2].saturating_add(walked.unreadable);
        if stop.load(Ordering::SeqCst) {
            return failed("stopped by the operator before it finished".into());
        }
        self.outcome(&want, (&root, &tree), scan, walked.cut)
    }

    fn outcome(
        &self,
        want: &Asked,
        (root, tree): (&Path, &Path),
        scan: Scan,
        ended: Option<walk::Cut>,
    ) -> Outcome {
        let shown_n = u64::try_from(scan.rows.len()).unwrap_or(u64::MAX);
        let cut = scan
            .total
            .saturating_sub(want.offset)
            .saturating_sub(shown_n);
        let skipped = Skipped {
            too_large: scan.skipped[0],
            not_text: scan.skipped[1],
            unreadable: scan.skipped[2],
            ignored: scan.skipped[3],
        };
        // A walk that ended early left an unknown number: at least one.
        let missed = cut.saturating_add(u64::from(ended.is_some()));
        let found = search_cover(&skipped, missed);
        let left = scan
            .skipped
            .iter()
            .fold(missed, |sum, n| sum.saturating_add(*n));
        let rel = root
            .strip_prefix(tree)
            .ok()
            .and_then(|p| p.to_str())
            .unwrap_or("");
        let rel = if rel.is_empty() { "." } else { rel };
        let at = pinned_at(tree, rel);
        let mut text = scan.rows.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&format!(
            "# {} of {} {} shown; searched {} files; skipped {} (too_large {}, not_text {}, unreadable {}, ignored {}); matches cut {}\n",
            shown_n,
            scan.total,
            if want.paths_only { "paths" } else { "matches" },
            scan.searched,
            skipped.too_large + skipped.not_text + skipped.unreadable + skipped.ignored,
            skipped.too_large,
            skipped.not_text,
            skipped.unreadable,
            skipped.ignored,
            cut
        ));
        let looked = match ended {
            Some(walk::Cut::Entries(n)) => Some((n, "the most one search looks at")),
            Some(walk::Cut::Time(n)) => Some((n, "the time one search has")),
            Some(walk::Cut::Stopped) | None => None,
        };
        if let Some((entries, why)) = looked {
            text.push_str(&format!(
                "# not all of it was searched: it stopped after {entries} entries, {why}; folders nearest the top came first\nnext: search again with \"path\": a folder below {rel}\n"
            ));
        }
        if cut > 0 {
            let mut next = serde_json::json!({
                "path": want.root, "limit": want.limit,
                "offset": want.offset.saturating_add(shown_n),
                "regex": want.regex,
            });
            if let Some(glob) = want.glob.as_ref().filter(|_| !want.paths_only) {
                next["glob"] = serde_json::json!(glob);
            }
            text.push_str(&format!("next: search {:?} {next}\n", want.pattern));
        }
        Outcome {
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("{rel}@{at}")),
                coverage: match found {
                    Found::Complete => Coverage::Whole,
                    Found::Partial => Coverage::Partial { left },
                },
                lines: None,
            },
        }
    }
}
