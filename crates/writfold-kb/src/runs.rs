//! KB runs: `runs/<id>/manifest.json` (the shape the prototype reads, which
//! rejects unknown keys and knows only the state `open`; its `state` is read
//! here and indexed as the record's status), Writfold's
//! sidecar `runs/<id>/writfold-run.json` (the working repository, branch,
//! worktree and base commit, and the `closed` state), `checkpoint.md`, and
//! the local current-run pointers under `<git dir>/writfold/`
//! ([`seat`]).
pub mod brief;
mod brief_runs;
pub mod checkpoint;
pub mod facts;
pub mod key;
pub mod policy;
pub mod reopened;
pub mod state;
pub mod verb;
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::parse::json::line_of;
use crate::session::Session;
use crate::vocab::row::record_row;
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_core::runs::{Sidecar, State, state as core_state};

pub use crate::layout::SIDECAR;
pub use crate::workspace::seat::{
    find_run_dir as find_dir, list_run_dirs as list_dirs, run_dir as dir_of,
};
/// Sidecar fields shown with a run, in order.
pub const PLACE: [&str; 5] = ["key", "repo", "branch", "worktree", "base"];

/// One checkpoint entry and the KB-relative file it lives in (#1774).
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub section: crate::model::Section,
}

/// Checkpoint files of a run directory in reading order (#1774): legacy
/// `checkpoint.md` first (when present), then `checkpoints/*.md` in name order.
pub fn checkpoint_files(root: &Path, run_dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let legacy = format!("{run_dir}/checkpoint.md");
    if root.join(&legacy).symlink_metadata().is_ok() {
        out.push(legacy);
    }
    let dir = root.join(run_dir).join("checkpoints");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                (!name.starts_with('.') && name.ends_with(".md")).then_some(name)
            })
            .collect();
        names.sort();
        for name in names {
            out.push(format!("{run_dir}/checkpoints/{name}"));
        }
    }
    out
}

/// The run's directory, root-relative.
pub fn dir(rec: &Rec) -> String {
    rec.path.rsplit_once('/').map_or("", |(d, _)| d).to_owned()
}

/// The sidecar's text and fields, if present and an object.
pub fn sidecar(session: &Session<'_>, rec: &Rec) -> Option<(String, Map<String, Value>)> {
    let text = session.text(&format!("{}/{SIDECAR}", dir(rec)))?;
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Some((text, map)),
        _ => None,
    }
}

/// What the sidecar says of the run's state, and the word it used: absent
/// when there is no file or no `state` key, unreadable when the file is
/// not a JSON object or its `state` is not a string. Read from the derived
/// index (`run_sidecars`) so listing or filtering open runs opens zero
/// closed-run files on disk (#1781).
fn said(session: &Session<'_>, rec: &Rec) -> (Sidecar, Option<String>) {
    let path = format!("{}/{SIDECAR}", dir(rec));
    let row: rusqlite::Result<(Option<String>, i64)> = session.conn.query_row(
        "SELECT state, unreadable FROM run_sidecars WHERE path = ?1",
        [&path],
        |r| Ok((r.get(0)?, r.get(1)?)),
    );
    match row {
        Ok((Some(word), 0)) => (Sidecar::Says(classify(&word)), Some(word)),
        Ok((None, 0)) => (Sidecar::Absent, None),
        Ok((_, _)) => (Sidecar::Unreadable, None),
        Err(rusqlite::Error::QueryReturnedNoRows) => (Sidecar::Absent, None),
        Err(_) => (Sidecar::Unreadable, None),
    }
}

/// Whether the run has a sidecar that cannot be read (its state reads
/// `other`, flagged `!sidecar-unreadable`).
pub fn unreadable(session: &Session<'_>, rec: &Rec) -> bool {
    said(session, rec).0 == Sidecar::Unreadable
}

/// Fold the run's write-once state changes (`runs/<run>/state/*.json`),
/// falling back to the sidecar's legacy `state` word when none exist (#1776).
pub fn folded(session: &Session<'_>, rec: &Rec) -> state::Folded {
    let (_, word) = said(session, rec);
    let legacy = word.as_deref().or(rec.status.as_deref());
    state::fold_dir(&session.ws.root, &dir(rec), legacy)
}

/// The effective state: folded write-once state changes when present (#1776),
/// else the sidecar's, else the manifest's, else `open`; a sidecar that cannot
/// be read makes the run `other` ([`writfold_core::runs::state`], law R).
pub fn state(session: &Session<'_>, rec: &Rec) -> String {
    let manifest = rec.status.clone().unwrap_or_else(|| "open".into());
    let (sidecar, word) = said(session, rec);
    if sidecar == Sidecar::Unreadable {
        return "other".into();
    }
    let f = state::fold_dir(
        &session.ws.root,
        &dir(rec),
        word.as_deref().or(Some(manifest.as_str())),
    );
    if f.has_changes {
        return f.word().into();
    }
    match core_state(sidecar, classify(&manifest)) {
        State::Open => "open".into(),
        State::Closed => "closed".into(),
        State::Other => match sidecar {
            Sidecar::Unreadable => "other".into(),
            Sidecar::Says(_) => word.unwrap_or(manifest),
            Sidecar::Absent => manifest,
        },
    }
}

/// Every checkpoint entry of `rec` in order: legacy `checkpoint.md` first,
/// then create-only `checkpoints/*.md` files in name order (#1774).
pub fn entries(session: &Session<'_>, rec: &Rec) -> Vec<Entry> {
    let run_dir = dir(rec);
    let mut out = Vec::new();
    for path in checkpoint_files(&session.ws.root, &run_dir) {
        let text = session.text(&path).unwrap_or_default();
        for section in crate::parse::sections(&text) {
            out.push(Entry {
                path: path.clone(),
                section,
            });
        }
    }
    out
}

/// The current run of the workspace's seat ([`seat`]): its
/// session's pointer, else its work tree's, else the shared one (refusing
/// another project's shared run in a known repository, #1612).
pub fn current_in(ws: &Workspace) -> Option<String> {
    crate::declared::applies::current_known(ws, &ws.seat).map(|(found, _)| found.id)
}

/// Point the clone's shared pointer at `id` (local, untracked state).
/// A seat making a run current goes through [`crate::workspace::seat::make_current`].
pub fn set_current(state: &Path, id: &str) -> Result<()> {
    crate::workspace::seat::make_current(state, &crate::workspace::seat::Seat::default(), id)
}

/// The current run of this session's seat.
pub fn current_of(session: &Session<'_>) -> Option<String> {
    current_in(session.ws)
}

/// The current run of this session's seat acting in `dir` (a guarded
/// command is judged where it acts), with the pointer that chose it: the
/// one gatherer both guards read a run through (#392, #1612).
pub fn found_at(session: &Session<'_>, dir: &Path) -> Option<crate::workspace::seat::Found> {
    let seat = session.ws.seat.moved_to(session.ws, dir);
    crate::declared::applies::current_known(session.ws, &seat).map(|(found, _)| found)
}

/// Whether a run other than `id` is open: a refusal then names the way
/// to attach this session to another one.
pub fn others_open(session: &Session<'_>, id: &str) -> bool {
    let runs = query::records(&session.conn, "kind = 'run' ORDER BY id", &[]);
    runs.unwrap_or_default()
        .iter()
        .any(|rec| rec.id != id && state(session, rec) == "open")
}

/// The run row (effective state, place fields) and the newest checkpoint
/// entry as a second row.
pub fn rows(session: &Session<'_>, rec: &Rec) -> Result<Vec<Row>> {
    let mut row = record_row(session, rec);
    row.kind = "run";
    row.status = Some(state(session, rec));
    let f = folded(session, rec);
    state::show_flags(&f, &mut row);
    if unreadable(session, rec) {
        row.flags.push("sidecar-unreadable".into());
    }
    reopened::show(session, rec, &mut row);
    for key in ["project", "mode", "created"] {
        if let Some(value) = rec.field(key) {
            row.more.push(field(
                key,
                &value,
                &rec.path,
                line_of(&session.text(&rec.path).unwrap_or_default(), key),
            ));
        }
    }
    let sidecar = sidecar(session, rec);
    let path = format!("{}/{SIDECAR}", dir(rec));
    for key in PLACE {
        if let Some((text, map)) = &sidecar
            && let Some(value) = map.get(key).and_then(Value::as_str)
        {
            row.more.push(field(key, value, &path, line_of(text, key)));
        } else if key == "worktree"
            && let Some(wt) = crate::workspace::seat::run_worktree(session.ws, &rec.id)
        {
            row.more.push(More {
                extra: Vec::new(),
                status: None,
                label: "field",
                text: format!("worktree={wt}"),
                path: None,
                line: None,
                flags: Vec::new(),
            });
        }
    }
    if current_of(session).as_deref() == Some(rec.id.as_str()) {
        row.flags.push("current".into());
    }
    row.more
        .extend(crate::agents::shown::summary(&session.ws.root, rec));
    let mut out = vec![row];
    out.extend(checkpoint(session, rec));
    Ok(out)
}

/// The row for a checkpoint file that gives no entry, and why.
fn unread(rec: &Rec, path: String, why: String) -> Row {
    Row {
        kind: "checkpoint",
        id: rec.id.clone(),
        status: Some("unreadable".into()),
        text: why,
        path: Some(path),
        flags: vec!["unreadable".into()],
        ..Row::default()
    }
}

/// [`unread`] for a run whose checkpoint file is unmerged: the views that
/// show entries name the file where they would have shown none.
pub fn unmerged_row(session: &Session<'_>, rec: &Rec) -> Option<Row> {
    let run_dir = dir(rec);
    for path in checkpoint_files(&session.ws.root, &run_dir) {
        if let Ok(text) = crate::files::text(session.ws.root.join(&path))
            && let Some(line) = crate::parse::unmerged(&text)
        {
            return Some(unread(rec, path, crate::parse::unmerged_reason(line)));
        }
    }
    None
}

/// Parse and gather from the same bytes. The packet cut and the ordinary
/// pager both need the cost of the *whole* newest entry (#418, #1774).
fn checkpoint(session: &Session<'_>, rec: &Rec) -> Option<Row> {
    let run_dir = dir(rec);
    let files = checkpoint_files(&session.ws.root, &run_dir);
    let mut total = 0usize;
    let mut last: Option<(String, String, crate::model::Section)> = None;
    for path in files {
        let file = session.ws.root.join(&path);
        let text = match writfold_runtime::fs::read_file_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !file.is_symlink() => continue,
            Err(e) => return Some(unread(rec, path, format!("cannot read checkpoint ({e})"))),
        };
        if let Some(line) = crate::parse::unmerged(&text) {
            return Some(unread(rec, path, crate::parse::unmerged_reason(line)));
        }
        let found = crate::parse::sections(&text);
        total += found.len();
        if let Some(entry) = found.into_iter().last() {
            last = Some((path, text, entry));
        }
    }
    let (path, text, entry) = last?;
    let mut row = Row {
        kind: "checkpoint",
        id: entry.name.clone(),
        text: format!("entry {total} of {total}"),
        path: Some(path.clone()),
        line: Some(entry.first),
        ..Row::default()
    };
    for (number, line) in (1..=entry.last).zip(text.lines()) {
        if number > entry.first && !line.trim().is_empty() {
            row.more.push(More {
                label: "note",
                text: line.trim().to_owned(),
                path: Some(path.clone()),
                line: Some(number),
                ..More::default()
            });
        }
    }
    Some(row)
}

fn field(key: &str, value: &str, path: &str, line: u32) -> More {
    More {
        extra: Vec::new(),
        status: None,
        label: "field",
        text: format!("{key}={value}"),
        path: Some(path.to_owned()),
        line: Some(line),
        flags: Vec::new(),
    }
}

/// Every run, newest activity first: the last checkpoint heading, else
/// `created`. Reads checkpoint headings from the derived `sections` table
/// so closed runs are never opened on disk (#1781).
pub fn all(session: &Session<'_>) -> Result<Vec<(Rec, String)>> {
    let found = query::records(&session.conn, "kind = 'run' ORDER BY id", &[])?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let mut last_section = std::collections::HashMap::<String, String>::new();
    let mut stmt = session.conn.prepare_cached(
        "SELECT path, name FROM sections \
         WHERE path >= 'runs/' AND path < 'runs0' \
         AND (path GLOB 'runs/*/checkpoint.md' \
              OR path GLOB 'runs/*/*/checkpoint.md' \
              OR path GLOB 'runs/*/checkpoints/*.md' \
              OR path GLOB 'runs/*/*/checkpoints/*.md') \
         ORDER BY path, ord",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (path, name) = row?;
        if let Some(rp) = crate::layout::split_run_path(&path) {
            last_section.insert(rp.dir.to_owned(), name);
        }
    }
    let mut out: Vec<(Rec, String)> = found
        .into_iter()
        .map(|rec| {
            let at = last_section
                .get(&dir(&rec))
                .cloned()
                .or_else(|| rec.created.clone())
                .unwrap_or_default();
            (rec, at)
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.id.cmp(&a.0.id)));
    Ok(out)
}

/// A state word, classified for the kernel: `open`, `closed`, else other.
pub fn classify(state: &str) -> State {
    match state {
        "open" => State::Open,
        "closed" => State::Closed,
        _ => State::Other,
    }
}

/// What the run list cannot show (#98): whether it may claim to be
/// complete ([`writfold_core::runs::complete`]), the `no_manifest` count,
/// and a note naming each run directory without `manifest.json` and each
/// `manifest.json` outside `runs/<id>/`.
pub fn inventory(session: &Session<'_>, answer: &mut crate::emit::Answer) -> Result<()> {
    let bare = query::runs_without_manifest(&session.conn)?;
    let stray = query::stray_manifests(&session.conn)?;
    let unreadable = query::unreadable_runs(&session.conn)?;
    if !writfold_core::runs::complete(unreadable, bare.len()) {
        answer.partial = true;
    }
    if !bare.is_empty() {
        answer.counts.push(("no_manifest", bare.len()));
        answer.notes.push(format!(
            "no manifest.json, so not listed: {}",
            bare.join(" ")
        ));
    }
    if !stray.is_empty() {
        answer.notes.push(format!(
            "only runs/<id>/manifest.json is a run; not runs: {}",
            stray.join(" ")
        ));
    }
    Ok(())
}
