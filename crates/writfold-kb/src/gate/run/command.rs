//! Command execution and publication, shared by gate run and handoff receive.
use super::{Done, Target, local_dir, name, next_seq, publish};
use crate::error::{KbError, Result};
use crate::gate::receipt::{self, Facts};
use crate::gate::{def, exec, premises, repos, retain, subject};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{Request, runs, time};
use writfold_core::gate::answered;

/// Record only: do not discover other definitions, select a current run,
/// or render gate status against the work tree after the command ran.
pub(crate) fn bound(
    session: &Session<'_>,
    tool: &GitTool,
    request: &Request,
    run: &str,
    subject: &subject::Subject,
    definition: &def::Definition,
    drift: impl Fn() -> Option<String>,
) -> Result<()> {
    let rec = super::open_target(session, Some(run))?;
    let premises = premises::capture(session, definition)?;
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
    };
    if let Some(why) = drift() {
        return Err(std::io::Error::other(format!("gate {}: {why}", definition.id)).into());
    }
    record(
        session.ws,
        tool,
        request,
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
/// and record the receipt.
pub(super) fn record<T>(
    ws: &Workspace,
    tool: &GitTool,
    request: &Request,
    t: &Target<'_>,
    now: i64,
    drift: impl FnOnce() -> Option<String>,
    finish: impl FnOnce(Done<'_>, Vec<String>) -> Result<T>,
) -> Result<T> {
    let (rec, subject, definition) = (t.rec, t.subject, t.definition);
    let git = tool.admit()?;
    let patterns = definition.patterns();
    let wanted = |p: &str| writfold_core::scope::in_scope(&patterns, p);
    let mut before = subject::snapshot(&git, subject, &wanted)?;
    before.attach(&git, ws, patterns.iter().copied());
    let scoped = before.scoped(&patterns);
    repos::readable(&scoped.digest, &patterns)?;
    let stem = name(&definition.id, now);
    let local = local_dir(ws, &rec.id, &stem)
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    let artifacts = local.join("artifacts");
    std::fs::create_dir_all(&artifacts)?;
    let repository_key =
        crate::gate::capture::repository_key(&ws.root, subject, definition, t.record.is_some());
    let evaluation = exec::run(
        definition,
        &subject.top,
        &artifacts,
        t.record.map(|(_, a)| a.id.as_str()),
    );
    std::fs::write(local.join("stdout.tail"), &evaluation.stdout.bytes)?;
    std::fs::write(local.join("stderr.tail"), &evaluation.stderr.bytes)?;
    let gathered = retain::gather(&artifacts, &definition.retain);
    let mut after = subject::snapshot(&git, subject, &wanted)?;
    after.attach(&git, ws, patterns.iter().copied());
    let record_moved = t.record.is_some_and(|(path, about)| {
        std::fs::read(ws.root.join(path)).map_or(true, |b| receipt::sha(&b) != about.digest)
    });
    let premise_moved = premises::moved_after(ws, tool, now, t.premises)?;
    let in_scope = after.commit != before.commit || after.scoped(&patterns) != scoped;
    let moved = in_scope || record_moved || !premise_moved.is_empty();
    let inputs_moved = drift();
    let bytes = receipt::bytes(&Facts {
        definition,
        run: &rec.id,
        repo: &subject.name,
        repository_key: repository_key.as_deref(),
        commit: before.commit.as_str(),
        scoped: &scoped,
        evaluation: &evaluation,
        subject_moved: moved || inputs_moved.is_some(),
        recorded: &time::stamp(now),
        seq: t.seq,
        kept: (!definition.retain.is_empty()).then_some(&gathered),
        record: t.record.map(|(_, a)| a),
        premises: t.premises,
    });
    let path = format!("{}/{}/{stem}.json", runs::dir(rec), receipt::DIR);
    let kept = gathered.kept();
    let mut notes: Vec<String> = (gathered.missing.iter())
        .map(|n| format!("retain: {n} was not kept (absent from {{artifacts}}, not a regular file, or past the size cap), so this receipt cannot pass"))
        .collect();
    notes.extend(premises::moved_note(&premise_moved));
    notes.extend(inputs_moved.clone());
    let evidence = retained(&runs::dir(rec), &stem, gathered);
    publish(ws, request, (&path, bytes), evidence)?;
    let done = Done {
        id: &definition.id,
        path: &path,
        local: Some(&local),
        outcome: writfold_core::gate::input::outcome(
            evaluation.ending,
            moved,
            answered(evaluation.ending, &definition.unknown_exit),
            kept,
            inputs_moved.is_none(),
        ),
        moved: in_scope || record_moved,
        evaluation: &evaluation,
        now,
        record: t.record.map(|(_, a)| a),
    };
    finish(done, notes)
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
