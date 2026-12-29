//! `plan repin --step --premise --revision --reason --by` (#327,
//! `docs/rfcs/2026-12-02-premise-pins.md`, "Adoption: implementation
//! amendment"): a person adopts, on the record, the present revision of one
//! premise of one done step. One create-new file ([`super::adoption`])
//! under the write lock, after a re-check that the ordinal is still the
//! next one for that premise ([`super::recheck`]). The done event, every
//! receipt and the fold are untouched: the adoption is a statement beside
//! the completion, not a new check, and `--by` is reported, not
//! authenticated.
//!
//! Whether it may be written is [`writfold_core::plan::adopt::check`];
//! finding the step, comparing the named revision with the present one
//! (text) and writing the file are tested here.
use super::adoption::{self, Adoption};
use super::premise::{self, JudgedPremise, Now};
use super::recheck::{Decided, mutation};
use super::{Loaded, PlanVerb, write};
use crate::emit::{More, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{runs, time};
use sha2::{Digest, Sha256};
use writfold_core::plan::adopt::{Named, Refusal, check};

/// The kernel's view of the run's adoptions, oldest first.
pub fn named(adoptions: &[Adoption]) -> Vec<Named> {
    (adoptions.iter())
        .map(|a| Named {
            step: a.node.as_bytes().to_vec(),
            record: a.premise.as_bytes().to_vec(),
        })
        .collect()
}

/// The `premise:` line of a premise read under an adoption:
/// `D-1 [adopted] recorded 3f2a1b0c, adopted 77d0e9a4 by owner: why`, the
/// present revision too when it is another, at the adoption's file.
pub fn line(j: &JudgedPremise, a: &Adoption) -> More {
    let now = match &j.now {
        Now::At { blob, .. } if *blob != a.to => format!(", now {}", premise::short(blob)),
        _ => String::new(),
    };
    More {
        label: "premise",
        text: format!(
            "{} [{}] recorded {}, adopted {}{now} by {}: {}",
            j.recorded.record,
            premise::word(j),
            premise::short(&j.recorded.blob),
            premise::short(&a.to),
            a.by,
            a.reason
        ),
        path: Some(a.path.clone()),
        line: Some(1),
        ..More::default()
    }
}

/// A revision as `plan status` prints it: eight or more hex digits.
fn revision(text: &str) -> Result<String> {
    let ok = (8..=64).contains(&text.len()) && text.chars().all(|c| c.is_ascii_hexdigit());
    match ok {
        true => Ok(text.to_ascii_lowercase()),
        false => Err(KbError::Usage(format!(
            "--revision {text:?} is not a revision: give the record's revision as plan status prints it (eight or more hex digits)"
        ))),
    }
}

/// What the request selects, as the run reads now.
struct Facts<'a> {
    at: usize,
    declared: Option<&'a premise::JudgedPremise>,
    in_force: String,
    present: Now,
}

/// Why an adoption is refused (exit 3); nothing is written.
fn refusal(why: &Refusal, loaded: &Loaded, f: &Facts<'_>, (id, named): (&str, &str)) -> KbError {
    let step = &loaded.graph.steps[f.at];
    let text = match why {
        Refusal::Closed => format!(
            "run {} is closed; reopen it with status {} --set open",
            loaded.rec.id, loaded.rec.id
        ),
        Refusal::NotDone => format!(
            "{} is {}: there is no completion to adopt a premise for",
            step.path,
            if step.skipped.is_some() {
                "skipped"
            } else {
                "not done"
            }
        ),
        Refusal::Superseded => format!(
            "{} is an earlier round of its loop: history is not adopted",
            step.path
        ),
        Refusal::Undeclared => {
            let ids: Vec<&str> = (step.premised.iter())
                .map(|j| j.recorded.record.as_str())
                .collect();
            format!(
                "the done event of {} recorded no premise {id} (it recorded: {}); only a premise the step declared can be adopted",
                step.path,
                if ids.is_empty() {
                    "none".into()
                } else {
                    ids.join(", ")
                }
            )
        }
        Refusal::Unresolved => format!("{id} does not resolve here ({})", premise::why(&f.present)),
        Refusal::NotNamed => {
            let now = match &f.present {
                Now::At { blob, .. } => premise::short(blob).to_owned(),
                _ => "unknown".into(),
            };
            format!(
                "{id} is at {now} now, not {named}; review the record as it is now and name that revision"
            )
        }
        Refusal::Same => format!(
            "{id} is at the revision in force ({}): nothing to adopt",
            premise::short(&f.in_force)
        ),
    };
    KbError::Refused(format!("not adopted: {text}; nothing written"))
}

/// The request's facts: the step by its exact path, the premise its done
/// event recorded under this ID, the revision in force, the present.
fn facts<'a>(session: &Session<'_>, loaded: &'a Loaded, path: &str, id: &str) -> Result<Facts<'a>> {
    let at = (loaded.graph.steps.iter().position(|s| s.path == path)).ok_or_else(|| {
        KbError::Refused(format!(
            "not adopted: {path} is not a step of run {}; nothing written",
            loaded.rec.id
        ))
    })?;
    let step = &loaded.graph.steps[at];
    let declared = step.premised.iter().find(|j| j.recorded.record == id);
    let in_force = declared.map_or_else(String::new, |j| match &j.adoption {
        Some(a) => a.to.clone(),
        None => j.recorded.blob.clone(),
    });
    let present = premise::present(session, &[id])
        .pop()
        .unwrap_or(Now::Unreadable);
    Ok(Facts {
        at,
        declared,
        in_force,
        present,
    })
}

/// `plan repin --step --premise --revision --reason --by`.
pub(super) fn adopt(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    verb: &PlanVerb,
    now: i64,
) -> Result<Output> {
    let PlanVerb::Repin {
        reason,
        by,
        run,
        repo,
        premise: Some(selected),
    } = verb
    else {
        return Err(KbError::Usage("plan repin --premise".into()));
    };
    let reason = crate::gate::statement::check_text("--reason", reason)?;
    let by = crate::gate::statement::check_text("--by", by)?;
    let named = revision(&selected.revision)?;
    let id = selected.premise.as_str();
    let session = Session::open(ws, Some(tool), false, now)?;
    let loaded = Loaded::open(&session, run.as_deref(), repo.as_deref(), &request.cwd)?;
    let f = facts(&session, &loaded, &selected.step, id)?;
    let step = &loaded.graph.steps[f.at];
    let node = writfold_core::plan::Node {
        done: step.done.is_some(),
        skipped: step.skipped.is_some(),
    };
    let present = match &f.present {
        Now::At { blob, .. } => Some(blob.as_bytes()),
        _ => None,
    };
    let is_named = present.is_some_and(|b| b.starts_with(named.as_bytes()));
    let superseded = loaded.graph.superseded(&step.path);
    let writable = write::writable(&loaded, &session);
    let decided = check(
        writable,
        &node,
        superseded,
        f.declared.is_some(),
        f.in_force.as_bytes(),
        present,
        is_named,
    );
    if let Err(why) = decided {
        return Err(refusal(&why, &loaded, &f, (id, &named)));
    }
    let new = written(ws, &loaded, &f, (reason, by), now)?;
    let run_id = loaded.rec.id.clone();
    drop(session);
    let run_dir = runs::dir(&loaded.rec);
    let bytes = adoption::bytes(&run_id, &new);
    let path = format!("{}/{}", adoption::dir(&run_dir), adoption::name(&new));
    let ops = [
        mutation(
            &loaded,
            Decided::Adoption {
                node: new.node.clone(),
                premise: new.premise.clone(),
                ordinal: new.ordinal,
            },
        ),
        Op::Create {
            path: path.clone(),
            bytes,
        },
    ];
    write::apply(ws, probe, &ops)?;
    let notes = vec![format!(
        "recorded {path} ({id} on {}: adopted {} in place of {}, by {}; a statement on the record, not a check: the done event and every receipt are unchanged, and a gate that no longer holds still needs gate run)",
        new.node,
        premise::short(&new.to),
        premise::short(&new.from),
        new.by
    )];
    let target = ("plan-repin", run_id.as_str(), repo.as_deref());
    write::answer(ws, tool, request, target, notes, now)
}

/// The adoption to write: the next ordinal for this premise of this step,
/// the done event and the SHA-256 of its bytes, the revision in force and
/// the one adopted.
fn written(
    ws: &Workspace,
    loaded: &Loaded,
    f: &Facts<'_>,
    (reason, by): (String, String),
    now: i64,
) -> Result<Adoption> {
    let step = &loaded.graph.steps[f.at];
    let (Some((done, _)), Some(j), Now::At { path, blob }) = (&step.done, f.declared, &f.present)
    else {
        return Err(KbError::Refused(
            "not adopted: nothing to adopt; nothing written".into(),
        ));
    };
    let read = crate::files::bytes(ws.root.join(done)).map_err(|e| {
        KbError::Refused(format!(
            "not adopted: {done} cannot be read ({e}); nothing written"
        ))
    })?;
    let (adoptions, _) = adoption::read(&ws.root, &runs::dir(&loaded.rec), &loaded.rec.id);
    Ok(Adoption {
        path: String::new(),
        node: step.path.clone(),
        premise: j.recorded.record.clone(),
        ordinal: adoption::next_ordinal(&adoptions, &step.path, &j.recorded.record),
        done: done.clone(),
        done_sha256: format!("sha256:{}", crate::hex::hex(&Sha256::digest(&read))),
        from: f.in_force.clone(),
        to_path: path.clone(),
        to: blob.clone(),
        reason,
        by,
        recorded: time::stamp(now),
        author: Some(crate::author::Stamp::for_workspace(ws)),
    })
}

/// Under the lock: the ordinal decided is still the next one for this
/// premise of this step ([`writfold_core::plan::recheck::still_stands`],
/// as a splice's ordinal is re-checked).
pub fn recheck(
    root: &std::path::Path,
    run_dir: &str,
    run: &str,
    d: (&str, &str, u64),
) -> Result<()> {
    use writfold_core::plan::recheck::{Decided as Kernel, still_stands};
    let (node, id, ordinal) = d;
    let (adoptions, _) = adoption::read(root, run_dir, run);
    let next = adoption::next_ordinal(&adoptions, node, id);
    let decided = Kernel::Splice {
        parent_current: false,
        ordinal,
    };
    match still_stands(&decided, true, false, next) {
        None => Ok(()),
        Some(_) => Err(KbError::Refused(format!(
            "the plan changed since this command read it (another adoption of {id} on {node} took ordinal {ordinal}); nothing written; rerun"
        ))),
    }
}
