//! `writfold kb snapshots check` (#1621): judge a crawl hand-in
//! (`writfold-crawl-report/2`) against an owed list and the committed bytes of
//! an attached store at one revision. Reads no work tree, opens no network,
//! touches no SQLite index, and writes at most `--out FILE` (`writfold-crawl-check/1`).
mod blobs;
mod render;
mod verify;

use crate::emit::{self, Frame, Output, Scope};
use crate::error::{KbError, Result};
use crate::index::{IndexState, Pin};
use crate::place::Place;
use crate::stale::repos;
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets};
use std::path::PathBuf;
use writfold_core::crawl::{Gate, Verdict};
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GateEntry, GitExecutable, KbRepository, gate_ls_tree, kb_commit, pinned_blobs,
};
use writfold_sources::instant;
use writfold_sources::snapshot::{OwedList, Report, parse_report_name, sha256_hex};

/// `writfold kb snapshots …` subcommands.
#[derive(Clone, Debug)]
pub enum SnapshotsVerb {
    Check(Box<Check>),
}

/// How the report inside the store is chosen.
#[derive(Clone, Debug)]
pub enum ReportPick {
    /// `--report PATH`: one committed path in the store.
    Path(String),
    /// `--report-newest FOLDER`: the report whose name sorts last in `FOLDER`.
    Newest(String),
}

/// Arguments of `writfold kb snapshots check`.
#[derive(Clone, Debug)]
pub struct Check {
    pub store: String,
    pub rev: Option<String>,
    pub report: ReportPick,
    pub owed: PathBuf,
    pub in_dir: Option<String>,
    pub allow_withheld: bool,
    pub out: Option<PathBuf>,
}

fn refused(msg: impl Into<String>) -> KbError {
    KbError::Refused(msg.into())
}

pub(crate) fn is_regular_mode(mode: u32) -> bool {
    mode == 0o100644 || mode == 0o100755
}

pub(crate) fn clean_rel(raw: &str) -> Result<String> {
    let trimmed = raw.trim_start_matches("./").trim_end_matches('/');
    if trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.split('/').any(|part| part == "..")
    {
        return Err(refused(format!(
            "{raw:?} is not a relative path inside the store"
        )));
    }
    Ok(trimmed.to_owned())
}

fn resolve_commit(
    git: &GitExecutable<'_>,
    git_dir: &std::path::Path,
    store: &super::Store,
    rev: Option<&str>,
) -> Result<GitObjectId> {
    match rev {
        Some(spec) => {
            let reads = KbRepository {
                git_dir,
                work_tree: None,
                programs: Programs::Off,
            };
            kb_commit(git, reads, spec, budgets()?, &CANCELLED)?.ok_or_else(|| {
                refused(format!(
                    "store {}: revision {spec:?} was not found",
                    store.name
                ))
            })
        }
        None => crate::declared::store_commit(git, git_dir, store)?
            .ok_or_else(|| refused(format!("store {}: no target commit was found", store.name))),
    }
}

struct ChosenReport<'a> {
    entry: &'a GateEntry,
    name_started: Option<i64>,
    folder_ok: bool,
    title_note: Option<String>,
}

fn pick_report<'a>(entries: &'a [GateEntry], pick: &ReportPick) -> Result<ChosenReport<'a>> {
    match pick {
        ReportPick::Path(raw) => {
            let path = clean_rel(raw)?;
            let entry = entries
                .iter()
                .find(|e| e.path == path && is_regular_mode(e.mode))
                .ok_or_else(|| {
                    refused(format!("report {path:?} is not a committed regular file"))
                })?;
            let base = path.rsplit('/').next().unwrap_or(&path);
            let name_started = parse_report_name(base);
            let title_note = name_started
                .is_none()
                .then(|| format!("report filename {base:?} does not begin with a UTC timestamp"));
            Ok(ChosenReport {
                entry,
                name_started,
                folder_ok: true,
                title_note,
            })
        }
        ReportPick::Newest(raw) => pick_newest_report(entries, raw),
    }
}

fn pick_newest_report<'a>(entries: &'a [GateEntry], raw: &str) -> Result<ChosenReport<'a>> {
    let folder = clean_rel(raw)?;
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    let mut folder_ok = true;
    let mut bad_entry: Option<String> = None;
    let mut best: Option<(&'a GateEntry, &str, i64)> = None;
    let mut any_in_folder = false;
    for entry in entries {
        let Some(rel) = entry.path.strip_prefix(&prefix) else {
            continue;
        };
        any_in_folder = true;
        if rel.contains('/') || !is_regular_mode(entry.mode) {
            folder_ok = false;
            if bad_entry.is_none() {
                bad_entry = Some(format!(
                    "report folder {raw:?} contains non-report entry {rel:?}"
                ));
            }
            continue;
        }
        match parse_report_name(rel) {
            Some(started) => {
                if best.as_ref().is_none_or(|(_, prev, _)| rel > *prev) {
                    best = Some((entry, rel, started));
                }
            }
            None => {
                folder_ok = false;
                if bad_entry.is_none() {
                    bad_entry = Some(format!(
                        "report folder {raw:?} holds {rel:?}, which is not a report name"
                    ));
                }
            }
        }
    }
    if !any_in_folder {
        return Err(refused(format!(
            "report folder {raw:?} has no committed files at this revision"
        )));
    }
    let (entry, _, started) =
        best.ok_or_else(|| {
            refused(bad_entry.clone().unwrap_or_else(|| {
                format!("report folder {raw:?} contains no valid report filename")
            }))
        })?;
    Ok(ChosenReport {
        entry,
        name_started: Some(started),
        folder_ok,
        title_note: bad_entry,
    })
}

fn exit_for(derived: Verdict, gate: Gate) -> u8 {
    match (gate, derived) {
        (Gate::Pass, _) => 0,
        (Gate::Unknown, _) => 2,
        (Gate::Fail, Verdict::Violated | Verdict::Gone) => 1,
        (Gate::Fail, _) => 3,
    }
}

fn write_out(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

struct LoadedStore {
    store: super::Store,
    git_dir: PathBuf,
    owed: OwedList,
    owed_sha256: String,
    in_prefix: String,
}

fn load_store_and_owed(ws: &Workspace, check: &Check) -> Result<LoadedStore> {
    let stores = super::read(&ws.root)?;
    let store = stores
        .get(&check.store)
        .ok_or_else(|| {
            refused(format!(
                "no store {:?} is declared ({}/)",
                check.store,
                super::DIR
            ))
        })?
        .clone();
    let found = super::resolve(Some(ws), &store);
    let git_dir = found.git_dir.ok_or_else(|| {
        refused(format!(
            "store {} cannot be read here ({}); check `writfold kb repos`",
            store.name, found.how
        ))
    })?;
    if repos::partial(&git_dir) {
        return Err(refused(format!(
            "store {} is a partial clone; fetch its blobs first",
            store.name
        )));
    }
    let owed_bytes = crate::files::whole(&check.owed)
        .map_err(|e| refused(format!("--owed {}: {e}", check.owed.display())))?;
    let owed_sha256 = sha256_hex(&owed_bytes);
    let owed_text = std::str::from_utf8(&owed_bytes)
        .map_err(|_| refused(format!("--owed {}: not UTF-8", check.owed.display())))?;
    let owed = OwedList::parse(owed_text)
        .map_err(|e| refused(format!("--owed {}: {e}", check.owed.display())))?;
    let in_prefix = match &check.in_dir {
        Some(dir) => clean_rel(dir)?,
        None => String::new(),
    };
    Ok(LoadedStore {
        store,
        git_dir,
        owed,
        owed_sha256,
        in_prefix,
    })
}

fn emit_answer(
    store: &str,
    commit: &GitObjectId,
    report_path: &str,
    place: &Place,
    answer: &emit::Answer,
    judged: &verify::Judged,
) -> Result<Output> {
    let pin = Pin {
        head: Some(commit.as_str().to_owned()),
        dirty: 0,
        digest: commit.as_str().to_owned(),
    };
    let scope = Scope {
        pin: &pin,
        index: IndexState::Fresh,
        examined: 0,
        total: 0,
        unreadable: 0,
    };
    let frame = Frame {
        verb: "snapshots-check".to_owned(),
        args: vec![
            store.to_owned(),
            commit.as_str().to_owned(),
            report_path.to_owned(),
        ],
        budget: place.budget,
        cursor: place.cursor.clone(),
        json: place.json,
    };
    let mut output = emit::emit(answer, &frame, &scope)?;
    output.exit = exit_for(judged.derived, judged.gate);
    Ok(output)
}

/// Execute `writfold kb snapshots check`.
pub fn execute(ws: &Workspace, place: &Place, verb: &SnapshotsVerb, now: i64) -> Result<Output> {
    let SnapshotsVerb::Check(check) = verb;
    let loaded = load_store_and_owed(ws, check)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let commit = resolve_commit(&git, &loaded.git_dir, &loaded.store, check.rev.as_deref())?;
    let kinds = crate::stale::kinds::read(&ws.root)?;
    let entries = gate_ls_tree(&git, &loaded.git_dir, &commit, budgets()?, &CANCELLED)?;
    let chosen = pick_report(&entries, &check.report)?;
    let report_oid = GitObjectId::new(commit.format(), chosen.entry.id.clone())
        .map_err(|e| refused(format!("bad report blob ID: {e}")))?;
    let report_bytes = pinned_blobs(&git, &loaded.git_dir, &[report_oid], budgets()?, &CANCELLED)?
        .pop()
        .ok_or_else(|| refused("report blob could not be read"))?;
    let report_sha256 = sha256_hex(&report_bytes);
    let report =
        Report::parse(&report_bytes).map_err(|e| refused(format!("{}: {e}", chosen.entry.path)))?;
    let titled = chosen.folder_ok
        && chosen.name_started.is_some()
        && chosen.name_started == instant::parse(&report.started);
    let title_note = chosen.title_note.or_else(|| {
        (!titled).then(|| {
            format!(
                "report filename {:?} disagrees with report started {:?}",
                chosen.entry.path, report.started
            )
        })
    });
    let judged = verify::judge(
        verify::Context {
            git: &git,
            git_dir: &loaded.git_dir,
            commit: &commit,
            entries: &entries,
            kinds: &kinds,
            in_prefix: &loaded.in_prefix,
            allow_withheld: check.allow_withheld,
            now,
            titled,
        },
        &loaded.owed,
        &report,
    )?;
    let (answer, check_report) = render::build(
        render::Meta {
            store: &loaded.store.name,
            commit: commit.as_str(),
            report_path: &chosen.entry.path,
            report_sha256: &report_sha256,
            owed_sha256: &loaded.owed_sha256,
            now,
            title_note,
        },
        &loaded.owed,
        &report,
        &judged,
    );
    if let Some(out_path) = &check.out {
        write_out(out_path, &check_report.to_bytes())?;
    }
    emit_answer(
        &loaded.store.name,
        &commit,
        &chosen.entry.path,
        place,
        &answer,
        &judged,
    )
}
