//! `gate run <id>`: observe the subject, run the command, observe again,
//! and record one receipt in the run through the write protocol. The
//! retained output tails and the command's `{artifacts}` directory stay
//! local, under `<KB git dir>/writfold/gates/<run>/<receipt>/`: logs can be
//! large and can hold secrets, so only their digests are tracked. Files the
//! gate declares in `retain` are the exception: they are published with the
//! receipt, in the same write plan ([`super::retain`]).
mod command;
mod window;
use super::{def, exec, status, subject};
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, atomic};
use crate::{Request, runs, time};
pub(crate) use command::bound;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
pub(super) use window::Window;
use writfold_core::gate::Outcome;

/// The local directory of one receipt's tails and artifacts.
pub fn local_dir(ws: &Workspace, run: &str, stem: &str) -> Option<PathBuf> {
    let repo = ws.repo.as_ref()?;
    Some(
        repo.git_dir
            .join("writfold")
            .join("gates")
            .join(run)
            .join(stem),
    )
}

pub(super) fn name(id: &str, now: i64) -> String {
    let stamp = time::stamp(now);
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let mut salt = Sha256::new();
    salt.update(format!("{stamp}\0{}\0{id}", std::process::id()).as_bytes());
    salt.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
            .to_le_bytes(),
    );
    format!(
        "{id}-{compact}-{}",
        &crate::index::hex(&salt.finalize())[..6]
    )
}

/// One more than the highest `seq` among the run's valid receipts of
/// `gate` on `repo`: the judging order, with no clock in it.
fn next_seq(root: &Path, run_dir: &str, run: &str, repo: &str, gate: &str) -> u64 {
    let filings = status::Filings::read(root, run_dir, run);
    filings
        .valid(repo)
        .iter()
        .filter(|(_, r)| r.gate == gate)
        .map(|(_, r)| r.seq)
        .max()
        .unwrap_or(0)
        + 1
}

/// What a `gate run` is about once its prelude is done.
struct Target<'a> {
    rec: &'a crate::index::query::Rec,
    subject: &'a subject::Subject,
    definition: &'a def::Definition,
    seq: u64,
    /// The KB record the run is about, and where its file is (#295).
    record: Option<(&'a str, &'a super::record::About)>,
    /// The declared premises' revisions, read before anything runs (#326).
    premises: &'a [crate::plan::premise::Recorded],
    /// The change base handed to the command and recorded (#507).
    base: Option<&'a super::base::Captured>,
    /// What the run is about (`--about`, #1215).
    about: Option<&'a super::about::Given>,
}

fn open_target(session: &Session<'_>, named: Option<&str>) -> Result<crate::index::query::Rec> {
    let rec = super::target(session, named)?;
    if runs::state(session, &rec) == "closed" {
        return Err(KbError::Refused(format!(
            "run {} is closed; reopen it with status {} --set open",
            rec.id, rec.id
        )));
    }
    Ok(rec)
}

/// `--repo`, `--record` with `--base`, and the `--about` flags.
type Given<'a> = (
    Option<&'a Path>,
    (Option<&'a str>, Option<&'a str>),
    &'a [String],
);

pub(super) fn run(
    ws: &Workspace,
    tool: &GitTool,
    request: &Request,
    (named, id): (Option<&str>, &str),
    (repo, (record, asked), given): Given<'_>,
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let rec = open_target(&session, named)?;
    let subject = super::locate(&session, &rec, repo, &request.cwd)?.ok_or_else(|| {
        KbError::Refused("no subject repository: run inside one, or pass --repo DIR".into())
    })?;
    let definition = def::find_repository(&ws.root, Some(&subject.top), id)?;
    if definition.attested() {
        return Err(KbError::Refused(format!(
            "gate {id} is attested: it runs nothing; record a statement with gate attest {id} --statement TEXT --by WHO"
        )));
    }
    if definition.is_checklist() {
        return Err(KbError::Refused(format!(
            "gate {id} is a checklist: it runs nothing; record each item with gate cover {id} <item> supported REF…|not-applicable --reason TEXT --by WHO"
        )));
    }
    // Read and checked before anything is captured: a refusal writes nothing.
    let given = super::about::read(&definition, given, &request.cwd, &subject.top)?;
    let about = record
        .map(|named| super::record::read(&session, named))
        .transpose()?;
    if about.is_some() && definition.run_record() {
        return Err(KbError::Refused(format!(
            "gate {id} judges the run's own records: --record does not apply"
        )));
    }
    let premises = super::premises::capture(&session, &definition)?;
    let base = capture_base(&session, &subject, &definition, asked)?;
    let seq = next_seq(&ws.root, &runs::dir(&rec), &rec.id, &subject.name, id);
    let target = Target {
        rec: &rec,
        subject: &subject,
        definition: &definition,
        seq,
        record: about.as_ref().map(|(r, a)| (r.path.as_str(), a)),
        premises: &premises,
        base: base.as_ref(),
        about: given.as_ref(),
    };
    if definition.run_record() {
        let window = Window::read(&session, &rec)?;
        drop(session);
        return window::record(ws, tool, request, &target, window, now);
    }
    drop(session);
    command::record(
        ws,
        tool,
        request,
        &target,
        now,
        || super::inputs::moved(&definition.dir, &definition.inputs),
        |done, notes| answer(ws, tool, request, &target, done, notes),
    )
}

/// The change base a command gate hands over and records, resolved against
/// the commit it is about to be judged at (#507); nothing for a gate
/// without one, and a refusal for `--base` on such a gate. A run-record
/// gate takes no base.
pub(super) fn capture_base(
    session: &Session<'_>,
    subject: &subject::Subject,
    definition: &def::Definition,
    asked: Option<&str>,
) -> Result<Option<super::base::Captured>> {
    if definition.run_record() {
        return match asked {
            Some(_) => Err(KbError::Refused(format!(
                "gate {} judges the run's own records: --base does not apply",
                definition.id
            ))),
            None => Ok(None),
        };
    }
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    if definition.base.is_none() && asked.is_none() {
        return Ok(None);
    }
    let wanted = |_: &str| false;
    let head = subject::snapshot(git, subject, &wanted)?.commit;
    super::base::capture(git, subject, definition, (asked, &head))
}

/// Publish a receipt or statement with its guards and retained evidence.
pub(super) fn publish(
    ws: &Workspace,
    request: &Request,
    (path, bytes): (&str, Vec<u8>),
    mut ops: Vec<Op>,
) -> Result<()> {
    let state = ws
        .repo
        .as_ref()
        .map(|r| r.git_dir.join("writfold"))
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    ops.push(Op::Create {
        path: path.to_owned(),
        bytes,
    });
    atomic::apply(&ws.root, &state, &ops, request.probe)
}

struct Done<'a> {
    id: &'a str,
    path: &'a str,
    local: Option<&'a Path>,
    outcome: Outcome,
    moved: bool,
    evaluation: &'a exec::Evaluation,
    now: i64,
    record: Option<&'a super::record::About>,
    about: Option<&'a super::about::Values>,
}

/// The gate's row as `gate status` now derives it, with what was recorded.
fn answer(
    ws: &Workspace,
    tool: &GitTool,
    request: &Request,
    target: &Target<'_>,
    done: Done<'_>,
    notes: Vec<String>,
) -> Result<Output> {
    let (rec, subject) = (target.rec, target.subject);
    let session = Session::open(ws, Some(tool), false, done.now)?;
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    // The gate just run is shown even when the run's plan does not owe it.
    let mut filed = status::Filings::read(&ws.root, &runs::dir(rec), &rec.id);
    if target.definition.run_record() {
        filed.owed.records = crate::plan::owed(&session, rec)?.records;
    }
    if let Some(values) = done.about {
        filed.asked = super::about::Asked::one(done.id, super::about::texts(values));
    }
    let report = status::judge(&session, subject, &filed)?;
    let mut answer = Answer::default();
    let rows = status::rows(git, subject, &report, &filed)?;
    answer.rows = rows
        .into_iter()
        .filter(|r| r.kind == "gate" && r.id == done.id)
        .collect();
    // A record's receipt is not the repository's: its row and state are
    // the record's own (#295).
    let state = match done.record {
        Some(about) => record_state(&session, subject, &filed, &mut answer, done.id, about),
        None => report
            .gates
            .iter()
            .find(|j| j.definition.id == done.id)
            .map_or("unknown", |j| j.state.name()),
    };
    if state != "satisfied" {
        answer.counts.push((
            match state {
                "failed" => "failed",
                "stale" => "stale",
                _ => "unknown",
            },
            1,
        ));
    }
    let e = done.evaluation;
    let judged = report.gates.iter().find(|j| j.definition.id == done.id);
    answer
        .notes
        .extend(judged.map_or_else(Vec::new, super::about_rows::moved_notes));
    answer.notes.push(format!(
        "recorded {} ({} in {} ms)",
        done.path,
        done.outcome.name(),
        e.duration_ms
    ));
    ended_notes(&mut answer.notes, &done);
    if let Some(local) = done.local {
        answer.notes.push(format!(
            "output tails and artifacts (local, untracked): {}",
            local.display()
        ));
    }
    answer.notes.extend(notes);
    answer
        .notes
        .push("written to the KB work tree; commit it to share it".into());
    let frame = super::frame(
        request,
        "gate-run",
        vec![done.id.to_owned(), rec.id.clone()],
    );
    session.emit(&answer, &frame)
}

/// What went wrong while the command ran.
fn ended_notes(notes: &mut Vec<String>, done: &Done<'_>) {
    let e = done.evaluation;
    if e.error.as_deref() == Some(super::exec::STOPPED) {
        notes.push("stopped by the operator before it ended: the outcome is unknown".into());
    } else if let Some(why) = &e.error {
        notes.push(format!(
            "the command did not run: {why}; install it, name it by path, or list a wrapper's status in unknown_exit"
        ));
    }
    if e.timed_out {
        notes.push("the command ran past its timeout and was stopped".into());
    }
    if done.moved {
        notes.push("in-scope paths changed while the command ran: the outcome is unknown".into());
    }
}

/// The state of gate `id` for the record just run, and its row in place of
/// the repository's.
fn record_state(
    session: &Session<'_>,
    subject: &subject::Subject,
    filed: &status::Filings,
    answer: &mut Answer,
    id: &str,
    about: &super::record::About,
) -> &'static str {
    answer.rows = super::record::rows(filed)
        .into_iter()
        .filter(|r| r.id == id && r.text.ends_with(&format!("record={}", about.shown())))
        .collect();
    match super::record::judge(session, subject, filed, id, about) {
        Ok(s) => s.state.name(),
        Err(_) => "unknown",
    }
}
