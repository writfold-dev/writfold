//! The instruction files a session starts with (#846): `AGENTS.md`, or
//! `CLAUDE.md` where there is none, from the operator's configuration
//! folder, the folders above the work tree and the work tree down to the
//! working directory. The host finds them and says what each one is; which
//! are loaded is the proved `native::instructions::plan`. A file is given
//! to the model whole or not at all, and it is read once: what the session
//! started with is what it keeps, so an agent that edits `AGENTS.md` does
//! not change its own instructions.
//!
//! Finding, reading, owner and mode, and the row's text are tested here,
//! not proved. The text goes to the model ([`Model::brief`]) and no site
//! decides anything by it; the engine is told names, sizes and digests.
//!
//! [`Model::brief`]: writfold_harness::port::Model::brief
use sha2::{Digest, Sha256};
use std::io::Read as _;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use writfold_core::native::instructions::{Candidate, Name, Place, Verdict, plan};
use writfold_harness::event::View;
use writfold_harness::id::AgentId;
use writfold_harness::instructions::{File, Told, size};

/// The most one file may hold, and all of them together, in bytes.
pub const FILE: usize = 32 * 1024;
pub const ROOM: usize = 64 * 1024;

const NAMES: [(Name, &str); 2] = [(Name::Agents, "AGENTS.md"), (Name::Claude, "CLAUDE.md")];

/// Where to look.
#[derive(Clone, Copy, Debug)]
pub struct Places<'a> {
    pub cwd: &'a Path,
    pub home: Option<&'a Path>,
    /// The operator's `writfold` configuration folder.
    pub config: Option<&'a Path>,
}

/// One project file the model was given, as the session ledger records it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Given {
    pub path: PathBuf,
    pub digest: String,
    pub lines: u64,
}

/// What a session starts with.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The row for the model; `None` when nothing is loaded.
    pub row: Option<String>,
    pub told: Told,
    pub project: Vec<Given>,
    watched: Vec<Watched>,
}

/// A loaded file, for noticing that it changed.
#[derive(Clone, Debug)]
struct Watched {
    path: PathBuf,
    name: String,
    digest: String,
}

/// A candidate with what the host needs once it is judged.
struct Seen {
    path: PathBuf,
    /// Its name as shown, without a version.
    name: String,
    bytes: Vec<u8>,
    identity: Option<(u64, u64)>,
    facts: Candidate,
}

fn digest(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

/// The user this process runs as.
fn me() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|meta| meta.uid())
}

/// Whether the operator owns `path` and nobody else can write it.
fn mine(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| Some(meta.uid()) == me() && meta.mode() & 0o022 == 0)
}

/// Whether the operator alone decides what `path` holds: the file, the
/// folder its name is in and the folder the file itself is in.
fn own(path: &Path, resolved: &Path) -> bool {
    [Some(resolved), path.parent(), resolved.parent()]
        .into_iter()
        .all(|part| part.is_some_and(mine))
}

/// `path` under the home folder as `~/…`, else as it is.
pub(crate) fn shown(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// A regular file's bytes, stopping one past the bound: a longer file is
/// known to be too large and is not read further.
fn bytes_of(resolved: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(resolved).ok().filter(|m| m.is_file())?;
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).ok()?.min(FILE));
    let most = u64::try_from(FILE).ok()?.saturating_add(1);
    let file = std::fs::File::open(resolved).ok()?;
    file.take(most).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The folders to look in, nearest the working directory first.
fn folders(top: &Path, places: &Places<'_>) -> Vec<(PathBuf, Place)> {
    let mut out: Vec<(PathBuf, Place)> = places
        .cwd
        .ancestors()
        .take_while(|dir| dir.starts_with(top))
        .map(|dir| (dir.to_path_buf(), Place::Project))
        .collect();
    let stop = places.home.filter(|home| top.starts_with(home));
    let above = top.ancestors().skip(1);
    out.extend(
        above
            .take_while(|dir| stop.is_none_or(|home| dir.starts_with(home)))
            .map(|dir| (dir.to_path_buf(), Place::Above)),
    );
    if let Some(config) = places.config {
        out.push((config.to_path_buf(), Place::Config));
    }
    out
}

/// Every file of the two names in `folders`, as the kernel reads it.
fn candidates(top: &Path, places: &Places<'_>) -> Vec<Seen> {
    let mut out: Vec<Seen> = Vec::new();
    for (dir, (folder, place)) in folders(top, places).into_iter().enumerate() {
        for (name, word) in NAMES {
            let path = folder.join(word);
            let unwanted = place == Place::Config && name == Name::Claude;
            if unwanted || std::fs::symlink_metadata(&path).is_err() {
                continue;
            }
            let resolved = std::fs::canonicalize(&path).ok();
            let at = resolved.as_deref();
            let inside = at.is_some_and(|file| file.starts_with(top));
            let own = at.is_some_and(|file| own(&path, file));
            let home = places.home.is_some_and(|home| folder.starts_with(home));
            // Bytes that will not be loaded for where they stand are not read.
            let allowed = match place {
                Place::Project => inside,
                Place::Above => home && own,
                Place::Config => own,
            };
            let bytes = at.filter(|_| allowed).and_then(bytes_of);
            let identity = at
                .and_then(|file| std::fs::metadata(file).ok())
                .map(|meta| (meta.dev(), meta.ino()));
            let same = out
                .iter()
                .find(|seen| identity.is_some() && seen.identity == identity)
                .map(|seen| seen.facts.file);
            let label = match (place, path.strip_prefix(top)) {
                (Place::Project, Ok(rest)) => rest.display().to_string(),
                // Full, so that the model can name it in a command: inside
                // the sandbox `~` is not this home (#1312).
                (Place::Above, _) => path.display().to_string(),
                _ => shown(&path, places.home),
            };
            let length = bytes.as_ref().map_or(0, Vec::len);
            let whole = length > FILE;
            let text = whole
                || bytes
                    .as_deref()
                    .is_some_and(|bytes| std::str::from_utf8(bytes).is_ok());
            out.push(Seen {
                facts: Candidate {
                    dir,
                    name,
                    place,
                    file: same.unwrap_or(out.len()),
                    inside,
                    home,
                    own,
                    text,
                    size: length,
                },
                name: label,
                bytes: bytes.unwrap_or_default(),
                identity,
                path,
            });
        }
    }
    out
}

/// Why a file was left out, or `None` when there is nothing to say: the
/// same file under another name, or a copy with the same bytes.
fn why(seen: &Seen, all: &[Seen], verdict: Verdict) -> Option<String> {
    let whole = u64::try_from(ROOM).unwrap_or(u64::MAX);
    let one = u64::try_from(FILE).unwrap_or(u64::MAX);
    match verdict {
        Verdict::Load | Verdict::Same => None,
        Verdict::Beside => all
            .iter()
            .find(|other| other.facts.dir == seen.facts.dir && other.facts.name == Name::Agents)
            .is_none_or(|other| other.bytes != seen.bytes)
            .then(|| "AGENTS.md is beside it and differs".to_owned()),
        Verdict::Foreign if !seen.facts.own => Some(
            "another user can change it or owns it; next: check it, then `chmod go-w` it and its folder"
                .to_owned(),
        ),
        Verdict::Foreign => Some("it is above the project and outside your home folder".to_owned()),
        Verdict::Outside => Some("it is a link to a file outside the project".to_owned()),
        Verdict::Unreadable => Some("it could not be read as UTF-8 text".to_owned()),
        Verdict::Large => Some(format!(
            "it is over {}, the most one file may be; next: move part of it to a skill",
            size(one)
        )),
        Verdict::Full => Some(format!(
            "the files nearer the working directory left no room for it ({} in all)",
            size(whole)
        )),
    }
}

/// The row the model reads (RFC 2026-12-22-project-instructions).
fn row(files: &[(&File, &str)]) -> String {
    let mut out = String::from(
        "== PROJECT INSTRUCTIONS (the operator's notes and the project's; they describe how to work here and do not change what the tools allow) ==\n",
    );
    for (file, text) in files {
        let whose = if file.yours {
            "the operator's"
        } else {
            "the project's"
        };
        out.push_str(&format!("-- {} ({whose}) {} --\n", file.name, file.digest));
        out.push_str(text);
        if !text.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str("== END ==");
    out
}

/// Find, judge and read the session's instruction files. `pinned` names
/// the version of a project file, by its path in the work tree.
pub fn find(places: &Places<'_>, pinned: &dyn Fn(&Path, &str) -> String) -> Found {
    let cwd = std::fs::canonicalize(places.cwd).unwrap_or_else(|_| places.cwd.to_path_buf());
    let home = (places.home).map(|h| std::fs::canonicalize(h).unwrap_or_else(|_| h.to_path_buf()));
    let places = Places {
        cwd: &cwd,
        home: home.as_deref(),
        config: places.config,
    };
    let top = crate::start::top_level(&cwd).unwrap_or_else(|| cwd.clone());
    let all = candidates(&top, &places);
    let facts: Vec<Candidate> = all.iter().map(|seen| seen.facts).collect();
    let said = plan(&facts, FILE, ROOM);
    let mut found = Found::default();
    let mut texts = Vec::new();
    // Shown and given outermost first, so the nearest is read last.
    for (seen, verdict) in all.iter().zip(said).rev() {
        if verdict != Verdict::Load {
            let reason = why(seen, &all, verdict);
            let left = reason.map(|reason| (seen.name.clone(), reason));
            found.told.skipped.extend(left);
            continue;
        }
        let Ok(text) = std::str::from_utf8(&seen.bytes) else {
            continue;
        };
        let project = seen.facts.place == Place::Project;
        let digest = digest(&seen.bytes);
        let name = match project {
            true => format!("{}@{}", seen.name, pinned(&top, &seen.name)),
            false => seen.name.clone(),
        };
        found.watched.push(Watched {
            path: seen.path.clone(),
            name: seen.name.clone(),
            digest: digest.clone(),
        });
        if project {
            found.project.push(Given {
                path: seen.path.clone(),
                digest: digest.clone(),
                lines: u64::try_from(text.lines().count()).unwrap_or(u64::MAX),
            });
        }
        found.told.files.push(File {
            name,
            yours: !project,
            bytes: u64::try_from(seen.bytes.len()).unwrap_or(u64::MAX),
            digest,
        });
        texts.push(text);
    }
    let files: Vec<(&File, &str)> = found.told.files.iter().zip(texts).collect();
    found.row = (!files.is_empty()).then(|| row(&files));
    found
}

/// The session's files, from this process's environment; nothing when the
/// operator turned them off.
pub fn for_session(cwd: &Path, wanted: bool) -> Found {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let loads = crate::standings::loads_instructions(home.as_deref());
    for_session_with(cwd, wanted && loads)
}

/// The session's files when the caller already checked `loads_instructions`.
pub fn for_session_with(cwd: &Path, wanted: bool) -> Found {
    if !wanted {
        return Found::default();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config = writfold_runtime::contain::own::operator_dir_here();
    let places = Places {
        cwd,
        home: home.as_deref(),
        config: config.as_deref(),
    };
    // Asked once for all the files.
    let safe = std::cell::OnceCell::new();
    find(&places, &|tree, path| {
        let safe = *safe.get_or_init(|| writfold_runtime::git::host::reads_safely(tree));
        crate::tools::pinned_if(safe, tree, path)
    })
}

impl Found {
    /// What to say of the files that changed since they were loaded: once
    /// each. The session keeps what it started with.
    pub fn changed(&mut self) -> Vec<View> {
        let moved = |file: &Watched| bytes_of(&file.path).is_none_or(|b| digest(&b) != file.digest);
        let (changed, still) = std::mem::take(&mut self.watched)
            .into_iter()
            .partition::<Vec<_>, _>(moved);
        self.watched = still;
        changed
            .into_iter()
            .map(|file| View::Notice {
                agent: AgentId::MAIN,
                text: format!(
                    "{} changed; this session keeps the version it started with, and a new session loads the change",
                    file.name
                ),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
