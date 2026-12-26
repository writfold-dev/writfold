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
mod said;
mod scope;
#[cfg(test)]
mod tests;
pub(crate) mod walk;

use super::failed;
use crate::roots::own;
pub use scope::listing;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Kind, Outcome, Tool};
use writfold_harness::wants::Act;
use writfold_harness::wants::{Places, Wants};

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
    /// The work folders (#1293).
    pub work: crate::work::Folders,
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
        (tree, outside, stop): (&Path, bool, &AtomicBool),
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
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let secret = &own::credential(home.as_deref());
        let parts: Vec<Scan> = std::thread::scope(|scope| {
            let jobs: Vec<_> = files
                .chunks(size)
                .map(|chunk| {
                    scope.spawn(move || {
                        self.scan_chunk((tree, (outside, secret), stop), matcher, chunk, last)
                    })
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
        (tree, (outside, secret), stop): (&Path, Within<'_>, &AtomicBool),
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
            let read = opened(&tree.join(rel), outside, secret)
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

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        crate::tools::effects::search(agent, want, places)
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let stop = self.stops.flag(call.id, call.agent);
        let outcome = self.search(call, claims, &stop);
        self.stops.done(call.id);
        outcome
    }
}

impl Search {
    fn search(&self, call: &Call, claims: &Claims<'_>, stop: &AtomicBool) -> Outcome {
        let want = asked(call);
        let folder = self.work.named(&want.root);
        let root = match folder
            .clone()
            .map_or_else(|| self.trees.root(call.agent, &self.tree), Ok)
        {
            Ok(root) => root,
            Err(why) => return failed(why),
        };
        let Ok(tree) = std::fs::canonicalize(&root) else {
            return failed("the work tree cannot be resolved".into());
        };
        let apart = super::beyond::held((call, claims), Act::Read, (&tree, &want.root));
        let outside = apart.is_some();
        // Beyond the trees the judged folder is the whole of what is looked
        // at; a file is looked for in its folder.
        let tree = match &apart {
            Some(real) if real.is_dir() => real.clone(),
            Some(real) => real.parent().map_or(tree, Path::to_owned),
            None => tree,
        };
        let root = apart.or_else(|| std::fs::canonicalize(tree.join(&want.root)).ok());
        let Some(root) = root.filter(|root| root.starts_with(&tree)) else {
            return failed(format!(
                "error: {} is not a path in the work tree; next: {}",
                want.root,
                listing("*")
            ));
        };
        let matcher = match matcher(&want) {
            Ok(matcher) => matcher,
            Err(why) => return failed(why),
        };
        if let Err(why) = claims.path(Act::Read, &root) {
            return failed(why);
        }
        let (root, glob) = scope::of((&tree, &root), want.glob.as_deref());
        let bounds = walk::Bounds::standard(stop);
        let walked = match outside {
            true => walk::without_git(&tree, &root, glob.as_deref(), &bounds),
            false => walk::files(&tree, &root, glob.as_deref(), &bounds),
        };
        let looked = u64::try_from(walked.files.len()).unwrap_or(u64::MAX);
        let matches = |rel: &&String| (glob.as_deref()).is_none_or(|glob| walk::matches(glob, rel));
        let mut files: Vec<String> = walked.files.iter().filter(matches).cloned().collect();
        // Nothing reached through a link swapped in during the walk.
        if outside {
            files.retain(|rel| super::beyond::open(&tree.join(rel)).is_ok());
        }
        let mut scan = if want.paths_only {
            let rows: Vec<String> = files.clone();
            Scan {
                searched: looked,
                total: u64::try_from(rows.len()).unwrap_or(u64::MAX),
                rows: rows
                    .into_iter()
                    .skip(usize::try_from(want.offset).unwrap_or(usize::MAX))
                    .take(usize::try_from(want.limit).unwrap_or(usize::MAX))
                    .collect(),
                skipped: [0; 4],
            }
        } else {
            self.scan((&tree, outside, stop), &want, &matcher, &files)
        };
        scan.skipped[3] = walked.ignored;
        // A path beyond the trees is named whole, so that it can be read.
        if outside {
            for row in &mut scan.rows {
                *row = format!("{}/{row}", tree.display());
            }
        }
        scan.skipped[2] = scan.skipped[2].saturating_add(walked.unreadable);
        if stop.load(Ordering::SeqCst) {
            return failed("stopped by the operator before it finished".into());
        }
        let cut = walked.cut.map(|cut| (cut, walked.cut_in.as_str()));
        said::outcome(
            &want,
            (&root, &tree, outside),
            scan,
            (cut, files.is_empty()),
        )
    }
}

/// How the lines are matched; the words of a pattern that cannot be.
fn matcher(want: &Asked) -> Result<Matcher, String> {
    match (want.paths_only, want.pattern.is_empty()) {
        (true, _) => Ok(Matcher::Literal(String::new())),
        (false, true) => Err(format!(
            "error: search needs a pattern; next: {}",
            listing("*")
        )),
        (false, false) if want.regex => match regex::Regex::new(&want.pattern) {
            Ok(re) => Ok(Matcher::Regex(re)),
            Err(why) => Err(format!(
                "error: {:?} is not a regular expression ({why}); next: search {}",
                want.pattern,
                serde_json::json!({"pattern": want.pattern})
            )),
        },
        (false, false) => Ok(Matcher::Literal(want.pattern.clone())),
    }
}

/// Whether the files lie beyond the trees, and the credential's numbers,
/// which no search reads.
type Within<'a> = (bool, &'a [(u64, u64)]);

/// A file of a search, opened to be read: beyond the trees through the
/// checked descriptor, and never the stored credential.
fn opened(path: &Path, outside: bool, secret: &[(u64, u64)]) -> std::io::Result<std::fs::File> {
    let file = match outside {
        true => super::beyond::open(path).map_err(std::io::Error::other)?,
        false => writfold_runtime::fs::open_regular_file(path)?,
    };
    match secret.contains(&own::number(&file.metadata()?)) {
        true => Err(std::io::ErrorKind::PermissionDenied.into()),
        false => Ok(file),
    }
}
