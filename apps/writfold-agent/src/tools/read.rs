//! `read PATH [La-Lb]`: lines of a file in the work tree (#468), each after
//! its number unless `plain` is asked for (#968), or of a
//! retained result, `read result:<call> [La-Lb]` (#534), or of an agent's
//! transcript, `read agent:<id> [La-Lb]` (#527), folded from the journal. The reply is the
//! exact byte slice of the selected lines; what the result may claim is the
//! proved `native::receipt::cover` over the proved `extent`, so a reply
//! that is not exactly those bytes (a file that is not UTF-8, for one)
//! covers `unknown`, never a part or the whole, and a range never claims
//! the whole file. The trailer's `left=` counts lines.
//!
//! A read takes in at most 16 MiB of a file of the trees, and 4 MiB of one
//! beyond them, in whole lines (#1628): a longer file says that there is
//! more, is covered only in part and is not counted as seen.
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
pub(crate) use crate::read_address as address;
pub(super) mod bound;
pub mod header;
mod picture;
mod pins;
mod stores;
#[cfg(test)]
mod tests;
mod untext;

use super::failed;
use super::retain::Retained;
use address::Address;
pub use bound::form;
pub use pins::Pins;
use std::path::{Path, PathBuf};
use writfold_core::extent::Lines;
use writfold_core::native::receipt::{Cover, cover};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::event::left_of;
use writfold_harness::id::AgentId;
#[cfg(test)]
use writfold_harness::tool::Status;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, ResultClass, Tool};
use writfold_harness::wants::Want;
use writfold_harness::wants::{Act, Places, Wants};
use writfold_runtime::git::start::{self, Does, Programs};

pub struct Read {
    pub tree: PathBuf,
    /// The session's KB, for `read kb:ID` (#1743).
    pub kb: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    /// The work folders (#1293).
    pub work: crate::work::Folders,
    /// What the session has read, for `edit` (#455).
    pub seen: crate::seen::Seen,
    /// What tools cut and the session kept (#534).
    pub retained: Retained,
    /// What Git said of a file, kept while the repository and the file
    /// are as they were when it answered (#532).
    pub pins: Pins,
    /// Session picture store and admission state (#1592, #1593).
    pub pictures: crate::pictures::Pictures,
}

/// The commit a clean, tracked file is read at, else `worktree`. The path
/// is taken literally (no pathspec magic), and an ignored file is listed,
/// so only a file the commit holds at these bytes is pinned to it.
pub(crate) fn pinned_at(tree: &Path, path: &str) -> String {
    pinned_if(writfold_runtime::git::host::reads_safely(tree), tree, path)
}

/// [`pinned_at`] for a caller that asked once, for all its files, whether
/// reading the tree runs no program from it.
pub(crate) fn pinned_if(safe: bool, tree: &Path, path: &str) -> String {
    if !safe {
        return "worktree".to_owned();
    }
    let git = |args: &[&str]| {
        let (subcommand, rest) = args.split_first()?;
        let does = Does::reading(subcommand, rest, Programs::Off);
        start::operator(tree, does, subcommand)
            .ok()?
            .env("GIT_LITERAL_PATHSPECS", "1")
            .args(rest)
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

/// What a call reads: either bytes to render as text, or an already-completed
/// picture/path-only outcome.
enum Loaded {
    Bytes(LoadedBytes),
    Outcome(Outcome),
}

struct LoadedBytes {
    bytes: Vec<u8>,
    /// Canonical work-tree or beyond-tree file path; `None` for non-tree
    /// addresses so they never populate `Seen` for `edit` or ask Git to pin.
    file: Option<PathBuf>,
    /// Whether `untext` checks apply (files and `git:` blobs).
    text_check: bool,
    /// A file beyond the trees: Git is not run there to pin it.
    apart: bool,
    /// What to say when only the start of the file was taken in.
    cut: Option<&'static str>,
    /// Present when reading `task:N` (#989), so `native::task::cover` applies.
    task: Option<writfold_core::native::task::Task>,
}

/// How much of one file a read takes in: of the trees, and beyond them,
/// where what lies is nothing the session measured.
pub(super) const MOST: u64 = 16 * 1024 * 1024;
pub(super) const BEYOND_MOST: u64 = 4 * 1024 * 1024;

const CUT: &str = "# cut: the file is larger than 16 MiB; only its start was read, and there is more\nnext: `run` with `sed -n 'A,Bp'` or `tail -n N` for the lines you need, or search it";
const BEYOND_CUT: &str = "# cut: the file is beyond the work tree and larger than 4 MiB; only its start was read\nnext: `run` with `read` for its folder, and take the part you need with `sed -n 'A,Bp'` or `tail -n N`";

impl Read {
    /// The judged file beyond the trees.
    fn load_beyond(&self, claimed: &Claimed, call: &Call, real: PathBuf) -> Result<Loaded, String> {
        claimed.of(Act::Read)?;
        let why = |why: String| format!("{}: {why}", call.subject);
        let mut open = super::beyond::open(&real).map_err(why)?;
        let kind = open.metadata().map_err(|e| why(e.to_string()))?;
        if kind.is_dir() {
            return Err(format!(
                "error: {} is a folder; next: search {}",
                call.subject,
                serde_json::json!({"path": call.subject})
            ));
        }
        if !kind.is_file() {
            return Err(why("not a regular file".to_owned()));
        }
        let prefix = picture::read_prefix(&mut open, header::HEADER_BYTES)
            .map_err(|e| why(e.to_string()))?;
        if let Some(done) = picture::maybe_picture(
            &self.pictures,
            claimed,
            call,
            &mut open,
            &prefix,
            kind.len(),
            (&real, true),
        ) {
            return Ok(Loaded::Outcome(done));
        }
        let rest_cap = BEYOND_MOST.saturating_sub(u64::try_from(prefix.len()).unwrap_or(u64::MAX));
        let (mut rest, more) =
            bound::start_of(&mut open, rest_cap).map_err(|e| why(e.to_string()))?;
        let mut bytes = prefix;
        bytes.append(&mut rest);
        Ok(Loaded::Bytes(LoadedBytes {
            bytes,
            file: Some(real),
            text_check: true,
            apart: true,
            cut: more.then_some(BEYOND_CUT),
            task: None,
        }))
    }

    /// The model saw `shown` of the file's `bytes`.
    fn saw(&self, call: &Call, file: &Path, bytes: &[u8], shown: std::ops::Range<usize>) {
        let digest = crate::seen::digest(bytes);
        (self.seen).returned(call.id, call.agent, file, digest, bytes.len(), shown);
    }

    fn load_address(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        tree: &Path,
    ) -> Result<Loaded, String> {
        let loaded = |bytes, text_check, cut, task| {
            Loaded::Bytes(LoadedBytes {
                bytes,
                file: None,
                text_check,
                apart: false,
                cut,
                task,
            })
        };
        match address::resolve(&call.subject)? {
            Address::Task(id) => {
                claims.act(Want::tree(Act::Read))?;
                match self.retained.tasks.snapshot(id) {
                    Some(snap) => Ok(loaded(snap.bytes, false, None, Some(snap.task))),
                    None => Err(format!(
                        "error: {} is not a task of this session",
                        call.subject
                    )),
                }
            }
            Address::Change(id) => {
                claims.act(Want::tree(Act::Read))?;
                match self.retained.proposals.get(id) {
                    Some(prop) => Ok(loaded(prop.render_diff().into_bytes(), false, None, None)),
                    None => Err(format!(
                        "error: {} is not a proposed change of this session",
                        call.subject
                    )),
                }
            }
            Address::Agent(path) => {
                claims.act(Want::tree(Act::Read))?;
                self.retained
                    .read_agent(call.agent, &path)
                    .map(|bytes| loaded(bytes, false, None, None))
            }
            Address::Agents => {
                claims.act(Want::tree(Act::Read))?;
                self.retained
                    .list_agents(call.agent)
                    .map(|bytes| loaded(bytes, false, None, None))
            }
            Address::Result(id) => {
                claims.act(Want::tree(Act::Read))?;
                self.retained
                    .get_for(call.agent, id)
                    .map(|bytes| loaded(bytes, false, None, None))
                    .ok_or_else(|| {
                        format!(
                            "error: {} is not retained: only output a tool cut in this session is kept; next: run the command again with its output sent to a file",
                            call.subject
                        )
                    })
            }
            Address::Git { rev, path, folder } => {
                self.load_git_address(call, claims, tree, (&rev, &path, folder))
            }
            Address::Kb(id) => {
                let claimed = claims.act(Want::tree(Act::Kb))?;
                let bytes = stores::load_kb(&claimed, &self.kb, tree, &id)?;
                Ok(loaded(bytes, false, None, None))
            }
            Address::File(_) => self.load_file(call, claims, tree),
        }
    }

    fn load_git_address(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        tree: &Path,
        (rev, path, folder): (&str, &str, bool),
    ) -> Result<Loaded, String> {
        let target = if path.is_empty() {
            tree.to_path_buf()
        } else {
            tree.join(path)
        };
        let claimed = claims.path(Act::Read, &target)?;
        let (bytes, cut) = stores::load_git(
            &claimed,
            &self.pins,
            tree,
            &call.subject,
            (rev, path, folder),
            (MOST, CUT),
        )?;
        Ok(Loaded::Bytes(LoadedBytes {
            bytes,
            file: None,
            text_check: !folder,
            apart: false,
            cut,
            task: None,
        }))
    }

    fn load_file(&self, call: &Call, claims: &Claims<'_>, tree: &Path) -> Result<Loaded, String> {
        // A work folder's file is named whole, and judged in that folder.
        let folder = self.work.named(&call.subject);
        let tree = folder.as_deref().unwrap_or(tree);
        if let Some(real) = super::beyond::held((call, claims), Act::Read, (tree, &call.subject)) {
            let claimed = claims.path(Act::Read, &real)?;
            return self.load_beyond(&claimed, call, real);
        }
        let file = tree.join(&call.subject);
        let inside = std::fs::canonicalize(&file)
            .ok()
            .zip(std::fs::canonicalize(tree).ok())
            .is_some_and(|(file, tree)| file.starts_with(tree));
        if !inside {
            claims.classify(ResultClass::NotFound);
            let name = call.subject.rsplit('/').next().unwrap_or("*");
            return Err(format!(
                "error: {} is not a file in the work tree; next: {}",
                call.subject,
                super::search::listing(name)
            ));
        }
        if file.is_dir() {
            let dir = call.subject.trim_end_matches('/');
            return Err(format!(
                "error: {} is a folder; next: {}",
                call.subject,
                super::search::listing(&format!("{dir}/"))
            ));
        }
        let claimed = claims.path(Act::Read, &file)?;
        claimed.of(Act::Read)?;
        let mut open =
            writfold_runtime::fs::open_regular_file(&file).map_err(|why| match why.kind() {
                std::io::ErrorKind::InvalidInput => {
                    format!("error: {} is not a regular file", call.subject)
                }
                _ => format!("{}: {why}", call.subject),
            })?;
        let meta_len = open.metadata().map(|m| m.len()).unwrap_or(0);
        let prefix = picture::read_prefix(&mut open, header::HEADER_BYTES)
            .map_err(|why| format!("{}: {why}", call.subject))?;
        if let Some(done) = picture::maybe_picture(
            &self.pictures,
            &claimed,
            call,
            &mut open,
            &prefix,
            meta_len,
            (tree, false),
        ) {
            return Ok(Loaded::Outcome(done));
        }
        let rest_cap = MOST.saturating_sub(u64::try_from(prefix.len()).unwrap_or(u64::MAX));
        let (mut rest, more) = bound::start_of(&mut open, rest_cap)
            .map_err(|why| format!("{}: {why}", call.subject))?;
        let mut bytes = prefix;
        bytes.append(&mut rest);
        Ok(Loaded::Bytes(LoadedBytes {
            bytes,
            file: std::fs::canonicalize(&file).ok(),
            text_check: true,
            apart: false,
            cut: more.then_some(CUT),
            task: None,
        }))
    }
}

/// `line` on a line of its own after `text`.
fn a_line_after(text: &mut String, line: &str) {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
}

impl Tool for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        crate::tools::effects::read(agent, want, places)
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let tree = match self.trees.root(call.agent, &self.tree) {
            Ok(tree) => tree,
            Err(why) => return failed(why),
        };
        let LoadedBytes {
            bytes,
            file,
            text_check,
            apart,
            cut,
            task,
        } = match self.load_address(call, claims, &tree) {
            Ok(Loaded::Bytes(loaded)) => loaded,
            Ok(Loaded::Outcome(done)) => return picture::finish_outcome(done, progress),
            Err(why) => return failed(why),
        };
        let left = left_of(&call.args);
        let args = if left.is_some() {
            ""
        } else {
            call.args.as_str()
        };
        if text_check && let Some(why) = untext::why(&bytes) {
            return untext::outcome(why);
        }
        let total = u64::try_from(bound::starts(&bytes).len()).unwrap_or(u64::MAX);
        let (range, plain) = bound::form(args);
        if let Some(why) = bound::misfit(&call.subject, range, total, cut) {
            return failed(why);
        }
        let (wanted, lines) = match match left {
            Some(most) => bound::within(&bytes, &call.subject, range, most),
            None => bound::select(&bytes, &call.subject, range),
        } {
            Ok(selected) => selected,
            Err(why) => return failed(why),
        };
        let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
        let mut text = String::from_utf8_lossy(slice).into_owned();
        // The reply is the text the model gets; the kernel compares it with
        // the selected bytes, so a lossy decoding is a gap.
        let raw = cover(&bytes, wanted, Some(wanted), bytes.len(), text.as_bytes());
        let covered = task.map_or(raw, |t| writfold_core::native::task::cover(t, raw));
        let last = lines
            .first
            .saturating_add(lines.returned)
            .saturating_sub(1)
            .max(lines.first);
        let pin = file.as_ref().map(|_| {
            if apart {
                "worktree".to_owned()
            } else {
                self.pins.at(&tree, &call.subject)
            }
        });
        let source = picture::source_of(&call.subject, pin, (lines.first, last));
        // Only a read that covers what it claims is something the model saw.
        if covered != Cover::Unknown
            && let Some(canonical) = file.filter(|_| cut.is_none())
        {
            self.saw(call, &canonical, &bytes, wanted.begin..wanted.end);
        }
        // What the kernel judged is the file's bytes; the numbers go on after.
        if !plain
            && !matches!(
                address::resolve(&call.subject),
                Ok(Address::Agent(_) | Address::Agents)
            )
        {
            text = bound::gutter(&text, lines.first);
        }
        if range.is_empty()
            && matches!(covered, Cover::Partial(_))
            && let Some(step) = bound::next(&call.subject, lines)
        {
            a_line_after(&mut text, &step);
        }
        picture::finish_read(cut, text, source, coverage(covered, lines), lines)
    }
}
