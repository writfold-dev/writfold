//! `plan revise`: a single append against the precise cut the user read.
//! No receipt, template, pin or earlier close is part of the write set.
use super::fold::Graph;
use super::recheck::{Decided, guard};
use super::revision::{self, Proposal, Revision};
use super::{Loaded, PlanVerb, drift, event, inventory, pin, required, write};
use crate::catalog::source::duplicate_key;
use crate::emit::Answers as _;
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{runs, time};
use serde_json::Value;
use std::path::Path;

fn refused(why: String) -> KbError {
    KbError::Refused(format!("plan revision refused: {why}; nothing written"))
}

/// Read the effective state from disk, not an index populated before taking
/// the lock. Only a genuinely absent sidecar falls back to the manifest.
fn state(dir: &Path, run: &str, file: &str) -> Option<bool> {
    let path = dir.join(file);
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let text = crate::files::text(path).ok()?;
    let obj: Value = serde_json::from_str(&text).ok()?;
    if duplicate_key(&text).is_some() || obj.get("run_id")?.as_str()? != run {
        return None;
    }
    if file == runs::SIDECAR && obj.get("schema")?.as_str()? != "writfold-run/1" {
        return None;
    }
    match obj.get("state")?.as_str()? {
        "open" => Some(false),
        "closed" => Some(true),
        _ => None,
    }
}

fn open(root: &Path, run_dir: &str, run: &str) -> Option<bool> {
    let dir = root.join(run_dir);
    if !dir.symlink_metadata().ok()?.is_dir() {
        return None;
    }
    let manifest = state(&dir, run, "manifest.json")?;
    let sidecar = match dir.join(runs::SIDECAR).symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Ok(_) => Some(state(&dir, run, runs::SIDECAR)?),
        Err(_) => return None,
    };
    let legacy = match sidecar {
        Some(true) => Some("closed"),
        Some(false) => Some("open"),
        None => Some(if manifest { "closed" } else { "open" }),
    };
    let folded = runs::state::fold_dir(root, run_dir, legacy);
    let effective_sidecar = if folded.has_changes {
        Some(folded.word() == "closed")
    } else {
        sidecar
    };
    Some(writfold_core::plan::recheck::writable(
        effective_sidecar,
        Some(manifest),
    ))
}

/// Also called by the `Op::Check` guard on a fresh fold. Never adopt a new
/// parent or policy for the caller. Premise or gate verdicts are not pins.
pub(super) fn recheck(
    root: &Path,
    run_dir: &str,
    run: &str,
    graph: &Graph,
    proposal: &Proposal,
) -> Result<()> {
    graph.resolved()?;
    let open = open(root, run_dir, run).ok_or_else(|| refused("unknown run state".into()))?;
    let repo = proposal
        .repo
        .as_ref()
        .map(|(top, name)| (top.as_path(), name.as_str()));
    let policy = inventory::read(root, run_dir, run).map_err(refused)?;
    let rules = required::find(root, repo)?;
    let locks = pin::required_in_force(&policy.pins)
        .is_some_and(|(_, pin)| pin.unskippable == rules.unskippable);
    let same = locks
        && policy.pins.len() == graph.policy_cut
        && required::missing_end(&rules, graph).is_empty()
        && matches!(
            drift::judge_at(root, graph, repo, (policy.pins, Vec::new())).1,
            writfold_core::policy::Pin::Same
        );
    revision::propose(graph, &proposal.parent, &proposal.steps, open, same).map_err(refused)?;
    Ok(())
}

fn coordinate(flag: &str, text: &str) -> Result<String> {
    let value = crate::gate::statement::check_text(flag, text)?;
    if value.chars().any(char::is_control) {
        return Err(KbError::Usage(format!(
            "{flag} cannot contain control characters"
        )));
    }
    Ok(value)
}

pub(super) fn revise(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    verb: &PlanVerb,
    now: i64,
) -> Result<Output> {
    let PlanVerb::Revise {
        run,
        parent,
        steps,
        reason,
        by,
        repo,
    } = verb
    else {
        return Err(KbError::Usage("plan revise".into()));
    };
    if steps.is_empty() || run.trim().is_empty() || parent.trim().is_empty() {
        return Err(KbError::Usage(
            "plan revise needs --run, --parent and --step".into(),
        ));
    }
    let reason = coordinate("--reason", reason)?;
    let by = coordinate("--by", by)?;
    let session = Session::open(ws, Some(tool), false, now)?;
    let loaded = Loaded::open(&session, Some(run), repo.as_deref(), &request.cwd)?;
    let run_dir = runs::dir(&loaded.rec);
    let proposal = Proposal {
        parent: parent.clone(),
        steps: steps.clone(),
        repo: loaded
            .subject
            .as_ref()
            .map(|s| (s.top.clone(), s.name.clone())),
    };
    let graph = &loaded.graph;
    recheck(&ws.root, &run_dir, run, graph, &proposal)?;
    let record = Revision {
        previous: graph.tip.clone(),
        parent: parent.clone(),
        policy: graph.policy_cut,
        steps: steps.clone(),
        by,
        reason,
        recorded: time::stamp(now),
        digest: String::new(),
        author: Some(crate::author::Stamp::for_workspace(ws)),
    };
    let (name, bytes) = record.encode(run).map_err(refused)?;
    let path = format!("{run_dir}/{}/{name}", event::DIR);
    let ops = [
        guard(&run_dir, run, Decided::Revise(proposal)),
        Op::Create {
            path: path.clone(),
            bytes,
        },
    ];
    drop(session);
    write::apply(ws, probe, &ops)?;
    let session = Session::open(ws, Some(tool), false, now)?;
    let after = super::fold::read(&ws.root, &run_dir, run);
    let answer = recorded(&after, &path);
    let frame = crate::gate::frame(request, "plan-revise", vec![run.clone(), path]);
    session.emit(&answer, &frame)
}

/// Confirm this publication, not the standing of every step. A stale done
/// step still reads stale on status and cannot turn a successful write into
/// a failed proposal. Never claim a new parent after a conflicting read.
fn recorded(after: &Graph, path: &str) -> Answer {
    let mut answer = Answer::default();
    answer.notes.push(format!(
        "recorded {path} in the KB work tree; commit it to share it"
    ));
    if let Some((file, revision, before)) = after.revisions.iter().find(|(f, _, _)| f == path)
        && after.obstruction.is_none()
        && let Some(parent) = &after.parent
    {
        answer
            .rows
            .push(super::status::revised(file, revision, before));
        answer.words.push(("parent", parent.clone()));
    } else {
        answer.partial = true;
        answer.notes.push("revision written but the route could not be confirmed; read plan status before continuing".into());
    }
    answer
}
