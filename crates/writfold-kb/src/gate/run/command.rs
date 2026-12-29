//! Command execution and publication, shared by gate run and handoff receive.
use super::{Done, Target, local_dir, name, next_seq, publish, seen};
use crate::error::{KbError, Result};
use crate::gate::receipt::{self, Facts};
use crate::gate::{attempts, base, def, exec, premises, repos, retain, subject};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{runs, time};
use writfold_core::gate::answered;

/// Record only: do not discover other definitions, select a current run,
/// or render gate status against the work tree after the command ran.
pub(crate) fn bound(
    session: &Session<'_>,
    tool: &GitTool,
    (probe, contain): (crate::write::Probe, &crate::gate::contain::Contain),
    (run, subject): (&str, &subject::Subject),
    (definition, asked): (&def::Definition, Option<&str>),
    drift: impl Fn() -> Option<String>,
) -> Result<()> {
    let rec = super::open_target(session, Some(run))?;
    let premises = premises::capture(session, definition)?;
    let base = super::capture_base(session, subject, definition, asked)?;
    let seq = next_seq(
        &session.ws.root,
        &runs::dir(&rec),
        run,
        &subject.name,
        &definition.id,
    );
    let target = Target {
        rec: &rec,
        subject,
        definition,
        seq,
        record: None,
        premises: &premises,
        base: base.as_ref(),
    };
    if let Some(why) = drift() {
        return Err(std::io::Error::other(format!("gate {}: {why}", definition.id)).into());
    }
    record(
        (session.ws, &session.ws.look, tool),
        (probe, contain),
        &target,
        session.now,
        drift,
        |done, _| {
            if let Some(why) = &done.evaluation.error {
                return Err(
                    std::io::Error::other(format!("gate {} did not run: {why}", done.id)).into(),
                );
            }
            Ok(())
        },
    )
}

/// A command gate: observe the subject, run the command, observe again,
/// and record the receipt. `before_look` may share the prelude's status look
/// (nothing wrote before the command); `after` always asks Git anew (#1760).
pub(super) fn record<T>(
    (ws, before_look, tool): (&Workspace, &crate::workspace::look::SharedLook, &GitTool),
    (probe, contain): (crate::write::Probe, &crate::gate::contain::Contain),
    t: &Target<'_>,
    now: i64,
    drift: impl FnOnce() -> Option<String>,
    finish: impl FnOnce(Done<'_>, Vec<String>) -> Result<T>,
) -> Result<T> {
    let (rec, subject, definition) = (t.rec, t.subject, t.definition);
    // A refusal to contain ends here, before anything is recorded.
    let guard = super::super::contain::guard(
        contain,
        definition.contain.as_ref(),
        (&definition.id, &ws.root),
    )?;
    let git = tool.admit()?;
    let patterns = definition.patterns();
    let before = observe_held(before_look, &git, ws, subject, &patterns)?;
    let scoped = before.scoped(&patterns);
    repos::readable(&scoped.digest, &patterns)?;
    let stem = name(&definition.id, now);
    let (local, artifacts) = workdirs(ws, &rec.id, &stem)?;
    let begun = begin(ws, contain, t, &stem)?;
    let path = begun.path.clone();
    let repository_key =
        crate::gate::capture::repository_key(&ws.root, subject, definition, t.record.is_some());
    let evaluation = exec::run(
        definition,
        &subject.top,
        &artifacts,
        (
            t.record.map(|(_, a)| a.id.as_str()),
            t.base.map(|b| b.commit.as_str()),
        ),
        guard.map(|g| g.holding(before.submodules())).as_ref(),
    );
    save_tails(&local, &evaluation)?;
    let declarations = super::super::declarations::read_handoff(&artifacts);
    let gathered = retain::gather(&artifacts, &definition.retain);
    let after = observe(&git, ws, subject, &patterns)?;
    let record_moved = record_changed(ws, t);
    let premise_moved = premises::moved_after(ws, tool, now, t.premises)?;
    let in_scope = after.commit != before.commit || after.scoped(&patterns) != scoped;
    let (base_was, base_now) = base::window(&git, subject, t.base, &before.commit);
    let window = (base_was.as_bytes(), base_now.as_bytes());
    let base_moved = writfold_core::gate::base::moved_during(window.0, window.1);
    let moved = in_scope || record_moved || !premise_moved.is_empty() || before.hides(&patterns);
    let inputs_moved = drift();
    let bytes = receipt_bytes(
        ws,
        t,
        repository_key.as_deref(),
        (&before, &scoped, &evaluation),
        (
            moved || inputs_moved.is_some() || base_moved,
            now,
            &gathered,
            declarations.as_ref(),
        ),
    );
    let kept = gathered.kept();
    let notes = notes_of(
        (&gathered, before.uncovered(subject, &patterns)),
        (&premise_moved, inputs_moved.clone(), base_moved),
    );
    let evidence = retained(&runs::dir(rec), &stem, gathered);
    publish(ws, probe, (&path, bytes), evidence)?;
    begun.close();
    let done = Done {
        id: &definition.id,
        path: &path,
        local: Some(&local),
        outcome: judged(
            (&evaluation, definition),
            (moved, inputs_moved.is_none(), kept),
            window,
        ),
        moved: (in_scope || record_moved)
            .then(|| moved_note(&before, &after, &scoped, &patterns, record_moved)),
        evaluation: &evaluation,
        now,
        record: t.record.map(|(_, a)| a),
    };
    finish(done, notes)
}

fn receipt_bytes(
    ws: &Workspace,
    t: &Target<'_>,
    repository_key: Option<&str>,
    (before, scoped, evaluation): (&subject::Snapshot, &subject::Scoped, &exec::Evaluation),
    (subject_moved, now, gathered, declarations): (
        bool,
        i64,
        &retain::Gathered,
        Option<&super::super::declarations::RecordedDecls>,
    ),
) -> Vec<u8> {
    receipt::bytes(&Facts {
        definition: t.definition,
        run: &t.rec.id,
        repo: &t.subject.name,
        repository_key,
        commit: before.commit.as_str(),
        scoped,
        evaluation,
        subject_moved,
        recorded: &time::stamp(now),
        seq: t.seq,
        kept: (!t.definition.retain.is_empty()).then_some(gathered),
        record: t.record.map(|(_, a)| a),
        premises: t.premises,
        base: t.base,
        declarations,
        saw: &seen(&ws.root, t, &scoped.digest),
    })
}

/// What the answer says moved. A `HEAD` that moved with the files in scope
/// as they were (another writer's commit, in a KB that commits) is named as
/// that: the command could read `HEAD` and the log, so the outcome stays
/// unknown.
fn moved_note(
    before: &subject::Snapshot,
    after: &subject::Snapshot,
    scoped: &subject::Scoped,
    patterns: &[&str],
    record_moved: bool,
) -> String {
    if !record_moved && after.scoped(patterns) == *scoped {
        let (from, to) = (before.commit.as_str(), after.commit.as_str());
        return format!(
            "HEAD moved from {} to {} while the command ran: the outcome is unknown; run the gate again",
            from.get(..7).unwrap_or(from),
            to.get(..7).unwrap_or(to)
        );
    }
    "in-scope paths changed while the command ran: the outcome is unknown".into()
}

/// Counted outside the process before the command runs (#456): the attempt
/// is written first, and one that cannot be recorded is not run. The path
/// is the receipt the attempt will file.
fn begin<'a>(
    ws: &'a Workspace,
    contain: &crate::gate::contain::Contain,
    t: &Target<'_>,
    stem: &str,
) -> Result<Begun<'a>> {
    let path = format!("{}/{}/{stem}.json", runs::dir(t.rec), receipt::DIR);
    let at = (t.definition.id.as_str(), t.subject.name.as_str());
    let by = contain.by.as_deref();
    attempts::open(ws, &t.rec.id, at, (stem, &path, by)).map_err(KbError::Refused)?;
    Ok(Begun {
        ws,
        run: t.rec.id.clone(),
        stem: stem.to_owned(),
        path,
        closed: false,
    })
}

/// An attempt begun in this process. Closed with its filing; one that this
/// process leaves by an error is closed as the receipt it filed, or as
/// failed when none was. A process that is killed closes nothing: that open
/// attempt is what the agent's resume reconciles.
struct Begun<'a> {
    ws: &'a Workspace,
    run: String,
    stem: String,
    path: String,
    closed: bool,
}

impl Begun<'_> {
    fn close(mut self) {
        attempts::close(self.ws, &self.run, &self.stem, &self.path);
        self.closed = true;
    }
}

impl Drop for Begun<'_> {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        if self.ws.root.join(&self.path).is_file() {
            attempts::close(self.ws, &self.run, &self.stem, &self.path);
        } else {
            attempts::resolve(self.ws, &self.run, &self.stem, None).unwrap_or_default();
        }
    }
}

const BASE_MOVED: &str = "the base changed while the command ran: the outcome is unknown";

/// The run's outcome: the ending's word, the subject, the inputs and the
/// base each held still while the command ran.
fn judged(
    (evaluation, definition): (&exec::Evaluation, &def::Definition),
    (moved, inputs_held, kept): (bool, bool, writfold_core::gate::Kept),
    window: (&[u8], &[u8]),
) -> writfold_core::gate::Outcome {
    writfold_core::gate::base::outcome(
        evaluation.ending,
        moved,
        answered(evaluation.ending, &definition.unknown_exit),
        kept,
        inputs_held,
        window.0,
        window.1,
    )
}

/// The subject as it is now, reusing the prelude's status look when shared
/// (#1760).
fn observe_held(
    look: &crate::workspace::look::SharedLook,
    git: &writfold_runtime::git::GitExecutable<'_>,
    ws: &Workspace,
    subject: &subject::Subject,
    patterns: &[&str],
) -> Result<subject::Snapshot> {
    let wanted = |p: &str| subject.matches(patterns, p);
    let mut seen = subject::snapshot_held(look, git, subject, &wanted)?;
    seen.attach(git, ws, patterns.iter().copied());
    Ok(seen)
}

/// The subject as it is now, with a fresh `git status`, reusing verified
/// commit trees and index listings.
fn observe(
    git: &writfold_runtime::git::GitExecutable<'_>,
    ws: &Workspace,
    subject: &subject::Subject,
    patterns: &[&str],
) -> Result<subject::Snapshot> {
    let wanted = |p: &str| subject.matches(patterns, p);
    let mut seen = subject::snapshot_with(&ws.look, git, subject, &wanted)?;
    seen.attach(git, ws, patterns.iter().copied());
    Ok(seen)
}

/// The run's local directory and the `{artifacts}` directory inside it.
fn workdirs(
    ws: &Workspace,
    run: &str,
    stem: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let local = local_dir(ws, run, stem)
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    let artifacts = local.join("artifacts");
    std::fs::create_dir_all(&artifacts)?;
    Ok((local, artifacts))
}

fn save_tails(local: &std::path::Path, evaluation: &exec::Evaluation) -> Result<()> {
    std::fs::write(local.join("stdout.tail"), &evaluation.stdout.bytes)?;
    std::fs::write(local.join("stderr.tail"), &evaluation.stderr.bytes)?;
    Ok(())
}

/// The record this receipt is about, edited while the command ran (or gone).
fn record_changed(ws: &Workspace, t: &Target<'_>) -> bool {
    t.record.is_some_and(|(path, about)| {
        crate::files::whole(ws.root.join(path)).map_or(true, |b| receipt::sha(&b) != about.digest)
    })
}

/// The notes of a run: what was kept and what the subject's digest leaves
/// out, then what moved while the command ran.
fn notes_of(
    (gathered, uncovered): (&retain::Gathered, Vec<String>),
    (premise_moved, inputs_moved, base_moved): (&[String], Option<String>, bool),
) -> Vec<String> {
    let mut notes = missing_notes(gathered);
    notes.extend(premises::moved_note(premise_moved));
    notes.extend(inputs_moved);
    notes.extend(base_moved.then(|| BASE_MOVED.to_owned()));
    notes.extend(uncovered);
    notes
}

fn missing_notes(gathered: &retain::Gathered) -> Vec<String> {
    (gathered.missing.iter())
        .map(|n| format!("retain: {n} was not kept (absent from {{artifacts}}, not a regular file, or past the size cap), so this receipt cannot pass"))
        .collect()
}

fn retained(run_dir: &str, stem: &str, gathered: retain::Gathered) -> Vec<Op> {
    gathered
        .kept
        .into_iter()
        .map(|(name, bytes)| Op::Create {
            path: retain::path(run_dir, stem, &name),
            bytes,
        })
        .collect()
}

#[cfg(test)]
mod tests;
