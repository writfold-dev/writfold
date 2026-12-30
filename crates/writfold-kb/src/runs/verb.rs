//! `runs [--open] [--project P] [--plan] [--key K]` and `resume [<run>]`.
//!
//! `runs` lists every run, newest activity first, with its effective state
//! (the Writfold sidecar's `closed`, else the manifest's), where the work
//! happens and its last checkpoint. `resume` shows one run: the run, its
//! coverage counts, the items needing a recheck, the state of each defined gate
//! (`writfold kb gate`), the newest checkpoint entry, and the local
//! drafts and pending proposals of the run (or of no run). With no run
//! named it takes the current-run pointer, then the newest run of the
//! project inferred from the working directory, then the newest open run.
//! No liveness is claimed: there is no daemon.
mod idle;
mod packet;
mod plan;
mod unread;

pub use idle::{age as idle_age, idle, idle_runs};
pub use packet::packet;

use crate::emit::{Answer, More, Row, attach_command, run_arg, shell_word};
use crate::error::Result;
use crate::index::query::{self, Rec, Resolved};
use crate::runs;
use crate::session::Session;
use crate::verbs::{BOUNDARY, home, record_row};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::runs::{Shown, shown};

pub fn list(
    session: &Session<'_>,
    (open, project, key): (bool, Option<&str>, Option<&str>),
    plan: bool,
) -> Result<Answer> {
    let mut answer = Answer::default();
    let current = crate::declared::applies::current_in(session.ws);
    let (mut planned, mut unknown) = (0, 0);
    for (rec, at) in runs::all(session)? {
        let state = runs::state(session, &rec);
        let shown = shown(runs::classify(&state), open);
        if shown == Shown::Hidden || project.is_some_and(|p| rec.project.as_deref() != Some(p)) {
            continue;
        }
        if key.is_some() && key != carried_key(session, &rec).as_deref() {
            continue;
        }
        let (row, has_plan, partial) =
            run_row(session, (&rec, &at, state), current.as_deref(), plan);
        answer.partial |= partial;
        planned += usize::from(has_plan);
        unknown += usize::from(shown == Shown::Flagged);
        answer.rows.push(row);
    }
    if plan {
        answer.counts.push(("planned", planned));
    }
    if unknown > 0 {
        answer.counts.push(("vocab_unknown", unknown));
        answer.notes.push(format!(
            "{unknown} run(s) with a state other than open or closed; only closed is left out by --open"
        ));
    }
    runs::inventory(session, &mut answer)?;
    if answer.rows.is_empty() {
        answer.unknown = Some("no-record");
        answer.notes.push(BOUNDARY.into());
        answer.notes.push(start_note());
    }
    Ok(answer)
}

/// One run's `runs` row: state, place, plan position (with `plan`) and
/// last checkpoint; whether it has a plan entry and whether it was unreadable.
pub(crate) fn run_row(
    session: &Session<'_>,
    (rec, at, state): (&Rec, &str, String),
    current: Option<&str>,
    plan: bool,
) -> (Row, bool, bool) {
    let mut row = record_row(session, rec);
    row.kind = "run";
    let view = plan::view(&session.ws.root, rec, state == "closed", plan);
    if view.incomplete {
        row.flags.push("incomplete".into());
    }
    if shown(runs::classify(&state), false) == Shown::Flagged {
        row.flags.push("vocab=unknown".into());
    }
    // Two open runs carrying one key (two clones each opened one, then
    // merged): `runs::keyed` is ambiguous, so neither is the key's run.
    if state == "open"
        && let Some(key) = carried_key(session, rec)
        && runs::key::open(&runs::key::carrying(&session.ws.root, &key)).len() > 1
    {
        row.flags.push("duplicate-key".into());
    }
    let folded = runs::folded(session, rec);
    runs::state::show_flags(&folded, &mut row);
    if runs::unreadable(session, rec) {
        row.flags.push("sidecar-unreadable".into());
    }
    runs::reopened::show(session, rec, &mut row);
    row.status = Some(state);
    if current == Some(rec.id.as_str()) {
        row.flags.push("current".into());
    }
    let mut place = Vec::new();
    if let Some(p) = &rec.project {
        place.push(format!("project={p}"));
    }
    let sidecar = runs::sidecar(session, rec);
    let map = sidecar.as_ref().map(|(_, m)| m);
    for key in runs::PLACE {
        let found = map
            .and_then(|m| m.get(key).and_then(Value::as_str).map(str::to_owned))
            .or_else(|| {
                (key == "worktree")
                    .then(|| crate::workspace::seat::run_worktree(session.ws, &rec.id))
                    .flatten()
            });
        if let Some(v) = found {
            let shown = if key == "base" {
                v.get(..12).unwrap_or(&v)
            } else {
                &v
            };
            place.push(format!("{key}={shown}"));
        }
    }
    // A run with no project, place or base has no field line (#97).
    if !place.is_empty() {
        row.more.push(More {
            label: "field",
            text: place.join(" "),
            ..More::default()
        });
    }
    let planned = view.position.is_some();
    row.more.extend(view.position);
    let entries = runs::entries(session, rec);
    if let Some(entry) = entries.last() {
        let first = session
            .lines(&entry.path, entry.section.first + 1, entry.section.last)
            .into_iter()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        row.more.push(More {
            label: "checkpoint",
            text: format!("{at} {}", first.trim()),
            path: Some(entry.path.clone()),
            line: Some(entry.section.first),
            ..More::default()
        });
    }
    (row, planned, view.partial)
}

/// The key a run's sidecar carries (#244).
fn carried_key(session: &Session<'_>, rec: &Rec) -> Option<String> {
    let (_, map) = runs::sidecar(session, rec)?;
    map.get("key")?.as_str().map(str::to_owned)
}

fn start_note() -> String {
    "start a run: writfold kb checkpoint --new-run --project P --task T --note TEXT".into()
}

/// The run `resume` shows, or why there is none.
fn pick(
    session: &Session<'_>,
    named: Option<&str>,
    cwd: &Path,
) -> Result<std::result::Result<(Rec, &'static str), Answer>> {
    if let Some(name) = named {
        return Ok(match query::resolve(&session.conn, name)? {
            Resolved::One(rec) if rec.kind == "run" => Ok((*rec, "named run")),
            Resolved::Many(found) => Err(crate::verbs::ambiguous(session, name, &found)),
            _ => Err(crate::verbs::unknown(session, "no-record", name, &["run"])?),
        });
    }
    if let Some(id) = crate::declared::applies::current_in(session.ws)
        && let Some(rec) = query::record(&session.conn, &id)?
    {
        return Ok(Ok((rec, "local current-run pointer")));
    }
    let project = home::infer_in(session.ws, &session.conn, session.git.is_some(), cwd)?.project();
    // A run passed over is not taken back as the newest open one (#1582).
    let passed = crate::declared::applies::not_taken(session.ws, &session.ws.seat);
    let all = runs::all(session)?;
    let by_project = all
        .iter()
        .find(|(r, _)| project.is_some() && r.project == project);
    let open = all
        .iter()
        .find(|(r, _)| passed.is_none() && runs::state(session, r) != "closed");
    match by_project
        .map(|(r, _)| (r, "newest activity in this project"))
        .or_else(|| open.map(|(r, _)| (r, "newest non-closed run")))
    {
        Some((rec, why)) => Ok(Ok((rec.clone(), why))),
        None => {
            let mut answer = Answer {
                unknown: Some("no-record"),
                ..Answer::default()
            };
            answer.notes.push(BOUNDARY.into());
            answer.notes.extend(passed);
            answer.notes.push(start_note());
            Ok(Err(answer))
        }
    }
}

/// `resume <run> --here`: point the seat's pointers at an open run, then
/// answer as `resume`. A run that is closed or not in the KB is refused:
/// the seat may take a run exactly when `run.current` would then be met
/// ([`writfold_core::guard::require::run_current`]).
pub fn attach(session: &Session<'_>, named: &str, cwd: &Path) -> Result<(Answer, String)> {
    use crate::error::KbError;
    use writfold_core::guard::{Fact, require::run_current};
    let rec = match pick(session, Some(named), cwd)? {
        Ok((rec, _)) => rec,
        Err(answer) => return Ok((answer, named.to_owned())),
    };
    let open = runs::state(session, &rec) != "closed";
    if !matches!(run_current(true, open), Fact::Met) {
        return Err(KbError::Refused(format!(
            "run {} is closed; reopen it with status {} --set open",
            rec.id, rec.id
        )));
    }
    let Some(repo) = &session.ws.repo else {
        return Err(KbError::Refused(
            "the current-run pointers need a KB under Git".into(),
        ));
    };
    let seat = &session.ws.seat;
    let state_dir = repo.git_dir.join("writfold");
    crate::workspace::seat::make_current(&state_dir, seat, &rec.id)?;
    if let Some(ref git) = session.git
        && let Ok(Some(place)) = crate::write::run::observe_place(git, cwd)
        && let Some((_, wt)) = place.fields.iter().find(|(k, _)| *k == "worktree")
    {
        crate::workspace::seat::set_run_worktree(&state_dir, &rec.id, wt)?;
    }
    let (mut answer, id) = resume(session, Some(&rec.id), cwd)?;
    answer.notes.push(format!(
        "{} is now the current run here ({}); local pointers only, nothing to commit",
        rec.id,
        seat.describe()
    ));
    Ok((answer, id))
}

pub fn resume(session: &Session<'_>, named: Option<&str>, cwd: &Path) -> Result<(Answer, String)> {
    let (rec, source) = match pick(session, named, cwd)? {
        Ok(pick) => pick,
        Err(answer) => return Ok((answer, named.unwrap_or_default().to_owned())),
    };
    let mut answer = Answer::default();
    let mut rows = runs::rows(session, &rec)?;
    let tail = (rows.len() > 1).then(|| rows.remove(1));
    answer.rows.extend(rows);
    if let Some(row) = crate::plan::resume_row(session, &rec, cwd) {
        answer.partial |= row.status.as_deref() == Some("unreadable");
        answer.rows.push(row);
    }
    answer.rows.extend(coverage(session, &rec));
    let observed = crate::observe::summary(&session.ws.root, &runs::dir(&rec));
    answer.notes.extend(observed);
    let (gates, notes) = crate::gate::resume_rows(session, &rec, cwd);
    answer.rows.extend(gates);
    answer.notes.extend(notes);
    let (deliveries, notes) = crate::deliver::resume_rows(session, &rec);
    answer.rows.extend(deliveries);
    answer.notes.extend(notes);
    (answer.rows).extend(crate::agents::shown::rows(&session.ws.root, &rec));
    if named.is_none() {
        let passed = crate::declared::applies::not_taken(session.ws, &session.ws.seat);
        answer.notes.extend(passed);
    }
    answer
        .rows
        .extend(crate::write::artifact::rows(session, &rec)?);
    answer.rows.extend(tail);
    answer.rows.extend(drafts(session, &rec));
    answer.rows.extend(crate::proposal::rows(session, &rec.id));
    unread::add(&mut answer, &session.ws.root, &runs::dir(&rec));
    let id = shell_word(&rec.id);
    let selected = match runs::state(session, &rec).as_str() {
        "closed" => format!("{id} is closed; choose with writfold kb runs --open"),
        "open"
            if answer
                .rows
                .first()
                .is_some_and(|row| row.flags.iter().any(|f| f == "current")) =>
        {
            format!("{id} is current here")
        }
        "open" => match attach_command(&rec.id) {
            Some(command) => format!("{id}; to make it current here: {command}"),
            None => format!("{:?} cannot be stored in a current-run pointer", rec.id),
        },
        _ => format!("{id}; check its state with writfold kb runs"),
    };
    answer
        .notes
        .extend(crate::workspace::sync_state::resume_notes(
            session.ws, &rec.id,
        ));
    answer
        .notes
        .push(format!("selected by {source}: {selected}"));
    let top = crate::defs::files::enclosing(&session.ws.root, cwd);
    if !crate::gate::policy::configured(&session.ws.root, top.as_deref()) {
        answer
            .notes
            .push(crate::gate::policy::NONE_CONFIGURED.into());
    }
    Ok((answer, rec.id))
}

/// The unconfirmed local drafts of this run, or of no run, marked `!draft`.
fn drafts(session: &Session<'_>, rec: &Rec) -> Vec<Row> {
    let Some(repo) = &session.ws.repo else {
        return Vec::new();
    };
    let state = repo.git_dir.join("writfold");
    crate::draft::all(&state)
        .into_iter()
        .filter(|(_, d)| crate::draft::text(d, "run").is_none_or(|run| run == rec.id))
        .map(|(id, d)| {
            let first = crate::draft::body(&d)
                .and_then(|b| b.lines().find(|l| !l.trim().is_empty()).map(str::to_owned))
                .unwrap_or_else(|| "(no text yet)".into());
            Row {
                kind: "draft",
                status: Some(
                    if d.contains_key("ended") {
                        "ended"
                    } else {
                        "open"
                    }
                    .into(),
                ),
                text: first.trim().chars().take(120).collect(),
                path: crate::draft::path(&state, &id)
                    .ok()
                    .map(|p| p.display().to_string()),
                flags: vec!["draft".into()],
                more: vec![More {
                    label: "confirm",
                    text: format!(
                        "writfold kb checkpoint --from-draft {id} {}",
                        run_arg(&rec.id)
                    ),
                    ..More::default()
                }],
                id,
                ..Row::default()
            }
        })
        .collect()
}

/// Outcome counts from `coverage.json`, then one row per item whose
/// outcome is `needs-recheck`.
fn coverage(session: &Session<'_>, rec: &Rec) -> Vec<Row> {
    let path = format!("{}/coverage.json", runs::dir(rec));
    let Some(text) = session.text(&path) else {
        return Vec::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return vec![Row {
            kind: "coverage",
            id: rec.id.clone(),
            text: "unreadable coverage.json".into(),
            path: Some(path),
            flags: vec!["unverifiable".into()],
            ..Row::default()
        }];
    };
    let entries = map
        .get("entries")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut recheck = Vec::new();
    for (item, entry) in &entries {
        let outcome = entry
            .get("outcome")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        *counts.entry(outcome.to_owned()).or_default() += 1;
        if outcome == "needs-recheck" {
            recheck.push(item.clone());
        }
    }
    let summary: Vec<String> = counts.iter().map(|(k, n)| format!("{k}={n}")).collect();
    let mut rows = vec![Row {
        kind: "coverage",
        id: rec.id.clone(),
        text: if summary.is_empty() {
            "no entries".into()
        } else {
            summary.join(" ")
        },
        path: Some(path.clone()),
        line: Some(1),
        ..Row::default()
    }];
    for item in recheck {
        rows.push(Row {
            kind: "recheck",
            line: Some(crate::parse::json::line_of(&text, &item)),
            id: item,
            text: "needs-recheck".into(),
            path: Some(path.clone()),
            flags: vec!["stale".into()],
            ..Row::default()
        });
    }
    rows
}
