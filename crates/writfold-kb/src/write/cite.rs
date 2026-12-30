//! `cite make <repo> <path> <a-b>`: print a code citation token for lines
//! of a committed file. Only committed bytes are cited, at the commit of
//! `origin/HEAD` (else `HEAD`). A path whose work-tree bytes differ from
//! `HEAD` is refused unless `--allow-dirty`, which adds `dirty=<digest of
//! the work-tree bytes>`. Nothing is written; the token is printed for the
//! caller to place.
//!
//! The span reading and token rendering are `writfold_sources::citations`
//! (`code_token`, `span_of`), shared with the crawler.
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::stale::repos;
use crate::stale::target::{self as resolver, Asked as Ask};
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets};
use crate::{place::Place, write::atomic::digest};
use std::path::Path;
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, gate_ls_tree, pinned_blobs};
use writfold_sources::citations::{
    CodeFields, Lines, Spanned, code_token, seen, seen_of, source_token,
};
use writfold_sources::snapshot::{NotTaken, Snapshot as Record, parse_record_name};

pub use super::span::{Span, blobs, spans};

#[derive(Clone, Debug, Default)]
pub struct CiteMake {
    pub repo: String,
    pub path: String,
    pub first: u32,
    pub last: u32,
    pub allow_dirty: bool,
    pub sym: Option<String>,
    pub ttl: Option<String>,
}

/// The commit a citation pins and the URL to write: the target `stale`
/// will judge it at (#180), refused when that is ambiguous.
fn cited_commit(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    ask: &Ask<'_>,
) -> Result<(GitObjectId, Option<String>)> {
    let resolved = resolver::resolve(git, git_dir, ask)?;
    match resolved.commit {
        Some(rev) => Ok((rev, resolved.url)),
        None => Err(KbError::Refused(match resolved.why {
            Some(why) => format!(
                "{why}; next: add or fetch the remote that names {}, or add ref=REF to its line in <git dir>/writfold/repos",
                ask.repo
            ),
            None => "the repository has no commit".into(),
        })),
    }
}

/// The committed lines a citation pins: commit, the span read there, and
/// the work-tree digest when the file differs from `HEAD`.
struct Pinned {
    rev: GitObjectId,
    spanned: Spanned,
    dirty: Option<String>,
}

fn pinned(
    git: &GitExecutable<'_>,
    (dir, rev): (&Path, GitObjectId),
    path: &str,
    make: &CiteMake,
) -> Result<Pinned> {
    let git_dir = repos::git_dir(dir)
        .ok_or_else(|| KbError::Refused(format!("{} is not a repository", dir.display())))?;
    let want = Span {
        path: path.to_owned(),
        lines: Lines::Range(make.first, make.last),
    };
    let spanned = spans(git, &git_dir, rev.as_str(), std::slice::from_ref(&want))?
        .pop()
        .ok_or_else(|| KbError::Usage("no span was read".into()))?;
    let dirty = dirty(git, &git_dir, dir, path)?;
    if dirty.is_some() && !make.allow_dirty {
        return Err(KbError::Refused(format!(
            "{path} differs from HEAD in the work tree; commit it, or pass --allow-dirty to cite the committed bytes"
        )));
    }
    Ok(Pinned {
        rev,
        spanned,
        dirty,
    })
}

/// `url=` when no remote was chosen: the URL of the clone's first remote,
/// else its directory.
pub fn url(git_dir: &Path, dir: &Path) -> String {
    crate::declared::remote_urls(git_dir)
        .into_iter()
        .next()
        .unwrap_or_else(|| dir.to_string_lossy().into_owned())
}

fn checked(make: &CiteMake) -> Result<&str> {
    let path = make.path.trim_start_matches("./");
    if path.is_empty() || path.starts_with('/') || path.split('/').any(|p| p == "..") {
        return Err(KbError::Usage(format!(
            "{path:?} is not a path inside the repository"
        )));
    }
    if make.first == 0 || make.last < make.first {
        return Err(KbError::Usage(
            "the range must be a-b with 1 <= a <= b".into(),
        ));
    }
    if let Some(ttl) = &make.ttl
        && writfold_sources::citations::ttl(Some(ttl)).is_none()
    {
        return Err(KbError::Usage("--ttl is <N>d, <N>h or none".into()));
    }
    Ok(path)
}

/// The clone of an attached store of that name, as the store's own
/// declaration resolves it (#677): a store need not be in the repository map.
fn declared_store(ws: &Workspace, name: &str) -> Option<std::path::PathBuf> {
    let stores = crate::store::read(&ws.root).ok()?;
    let found = crate::store::resolve(Some(ws), stores.get(name)?);
    crate::store::snapshot::work_tree(&found.git_dir?)
}

/// The repository `cite make` reads for a line's `repo`, from `cwd`.
pub fn located(ws: &Workspace, repo: &str, cwd: &Path) -> Option<std::path::PathBuf> {
    repos::locate(Some(ws), repo, cwd).or_else(|| declared_store(ws, repo))
}

pub fn make(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    make: &CiteMake,
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let git = tool.admit()?;
    let path = checked(make)?;
    let dir = located(session.ws, &make.repo, &request.cwd).ok_or_else(|| {
        KbError::Refused(format!(
            "no local repository {:?} (map it in <git dir>/writfold/repos)",
            make.repo
        ))
    })?;
    let as_path = make.repo.contains('/') || make.repo.starts_with('.');
    let named_dir = repos::mapped(Some(session.ws), &make.repo).is_none() && as_path;
    let name = if named_dir {
        dir.file_name()
            .map_or_else(|| make.repo.clone(), |n| n.to_string_lossy().into_owned())
    } else {
        make.repo.clone()
    };
    let git_dir = repos::git_dir(&dir).unwrap_or_else(|| dir.clone());
    let pin_ref = repos::mapped_ref(Some(session.ws), &name);
    let declared = crate::declared::read(&session.ws.root)?;
    let ask = Ask {
        repo: &name,
        url: None,
        pin: pin_ref.as_deref(),
        named: as_path || repos::mapped(Some(session.ws), &name).is_some(),
        declared: crate::declared::find(&declared, &name),
    };
    let (rev, chosen_url) = cited_commit(&git, &git_dir, &ask)?;
    let pin = pinned(&git, (&dir, rev), path, make)?;
    let url = match chosen_url {
        Some(url) => url,
        None => url(&git_dir, &dir),
    };
    let text = code_token(&CodeFields {
        repo: &name,
        rev: pin.rev.as_str(),
        spanned: &pin.spanned,
        sym: make.sym.as_deref(),
        seen: &seen(now),
        ttl: make.ttl.as_deref(),
        url: &url,
        dirty: pin.dirty.as_deref(),
    })?;
    let (a, b) = (make.first, make.last);
    let mut rows = vec![Row {
        kind: "cite",
        id: format!("code:{name}:{path}:{a}-{b}"),
        text,
        ..Row::default()
    }];
    let mut notes = vec![format!(
        "cites {name}@{}:{path}:{a}-{b}",
        &pin.rev.as_str()[..12]
    )];
    match pair_row(&git, &git_dir, &pin.rev, path, now)? {
        Some(Ok(row)) => {
            rows.push(row);
            notes.push(PAIR_NOTE.to_owned());
        }
        Some(Err(why)) => notes.push(format!("the record beside it is not taken: {}", why.why())),
        None => {}
    }
    let answer = Answer {
        rows,
        notes,
        ..Answer::default()
    };
    let frame = Frame {
        verb: "cite-make".into(),
        args: vec![name, path.to_owned(), format!("{a}-{b}")],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

const PAIR_NOTE: &str =
    "pair: the source citation and the copy; the copy never revives an expired source";

/// The page citation for a copy with a snapshot record: the second half of
/// the pair, at the newest valid look (first record or confirmation, #1618).
fn pair_row(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    rev: &GitObjectId,
    path: &str,
    now: i64,
) -> Result<Option<std::result::Result<Row, NotTaken>>> {
    let record = match record_at(git, git_dir, rev, path, now)? {
        Some(Ok(record)) => record,
        Some(Err(why)) => return Ok(Some(Err(why))),
        None => return Ok(None),
    };
    let at = seen_of(&record.taken).unwrap_or_else(|| seen(now));
    Ok(Some(Ok(Row {
        kind: "cite",
        id: format!("{}:{}", record.source, record.locator),
        text: source_token(&record.source, &record.locator, &at, None)?,
        ..Row::default()
    })))
}

fn is_regular_mode(mode: u32) -> bool {
    mode == 0o100644 || mode == 0o100755
}

fn split_dir_base(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn pick_newest(
    siblings: &[(&str, bool, &str)],
    rec_blobs: &[Vec<u8>],
    file_sha: &str,
    now: i64,
) -> Option<std::result::Result<Record, NotTaken>> {
    let mut best: Option<(i64, bool, Record)> = None;
    let mut rejected: Option<NotTaken> = None;
    for ((rec_name, is_conf, _), bytes) in siblings.iter().zip(rec_blobs) {
        let Some(rec) = Record::parse(bytes).filter(|r| r.sha256 == file_sha) else {
            continue;
        };
        match rec.taken_for_record(rec_name, now) {
            Ok(seen)
                if best
                    .as_ref()
                    .is_none_or(|(s, c, _)| seen > *s || (seen == *s && (*is_conf || !*c))) =>
            {
                best = Some((seen, *is_conf, rec));
            }
            Ok(_) => {}
            Err(why) if rejected.is_none() || why == NotTaken::Ahead => rejected = Some(why),
            Err(_) => {}
        }
    }
    best.map(|(_, _, rec)| Ok(rec))
        .or_else(|| rejected.map(Err))
}

/// The newest valid snapshot record (first or confirmation) committed beside
/// `path` at `rev`, matching the bytes committed at `path` (#1618).
fn record_at(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    rev: &GitObjectId,
    path: &str,
    now: i64,
) -> Result<Option<std::result::Result<Record, NotTaken>>> {
    let (dir, base) = split_dir_base(path);
    let entries = gate_ls_tree(git, git_dir, rev, budgets()?, &CANCELLED)?;
    let Some(file_entry) = entries
        .iter()
        .find(|e| e.path == path && is_regular_mode(e.mode))
    else {
        return Ok(None);
    };
    let mut siblings: Vec<(&str, bool, &str)> = entries
        .iter()
        .filter(|e| is_regular_mode(e.mode))
        .filter_map(|e| {
            let (e_dir, e_base) = split_dir_base(&e.path);
            let parsed = (e_dir == dir).then(|| parse_record_name(e_base))??;
            (parsed.file() == base).then_some((e_base, parsed.is_confirmation(), e.id.as_str()))
        })
        .collect();
    if siblings.is_empty() {
        return Ok(None);
    }
    siblings.sort_by(|a, b| a.0.cmp(b.0));
    let mut ids = Vec::with_capacity(siblings.len() + 1);
    let Ok(file_id) = GitObjectId::new(rev.format(), file_entry.id.clone()) else {
        return Ok(None);
    };
    ids.push(file_id);
    for (_, _, oid) in &siblings {
        let Ok(id) = GitObjectId::new(rev.format(), (*oid).to_owned()) else {
            return Ok(None);
        };
        ids.push(id);
    }
    let read = pinned_blobs(git, git_dir, &ids, budgets()?, &CANCELLED)?;
    let Some((file_bytes, rec_blobs)) = read.split_first() else {
        return Ok(None);
    };
    Ok(pick_newest(&siblings, rec_blobs, &digest(file_bytes), now))
}

/// `Some(<12 hex of the work-tree bytes>)` when the work-tree file differs
/// from `HEAD:path` (or is missing); `None` when equal or bare.
fn dirty(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    dir: &Path,
    path: &str,
) -> Result<Option<String>> {
    if repos::git_dir(dir).as_deref() == Some(dir) {
        return Ok(None);
    }
    let committed = blobs(git, git_dir, "HEAD", &[path])?
        .pop()
        .flatten()
        .map(|(_, b)| b);
    let current = crate::files::whole(dir.join(path)).ok();
    Ok(match (committed, current) {
        (Some(a), Some(b)) if a == b => None,
        (_, Some(b)) => Some(digest(&b)[..12].to_owned()),
        (_, None) => Some("missing".into()),
    })
}
