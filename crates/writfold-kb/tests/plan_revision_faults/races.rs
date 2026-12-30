//! Publish a real competing command's files at Locked, before the first
//! guard runs. The delayed writer has already made its preflight decision.
#[path = "gates.rs"]
mod gates;
#[path = "withdraw.rs"]
mod withdraw;

use super::{
    Files, ORIGINAL, OTHER, REVISED, RUN, additions, advance, check, files, parent, planned,
    revise, revision, skip,
};
use crate::support::{TestResult, World};
use serde_json::Value;
use std::fs;
use std::sync::Mutex;
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::status::SetStatus;
use writfold_kb::write::{Step, Write};

// Only delayed requests install this synchronous function pointer.
// Serialize their injections, not the unrelated fixture or writer work.
static DELAYED: Mutex<()> = Mutex::new(());
static INJECT: Mutex<Option<(Step, Files)>> = Mutex::new(None);

fn inject(step: Step) {
    let Ok(mut pending) = INJECT.lock() else {
        return;
    };
    let Some((_, writes)) = pending.take_if(|(at, _)| step == *at) else {
        return;
    };
    drop(pending);
    for (path, bytes) in writes {
        assert!(!path.exists(), "already present: {}", path.display());
        let result = fs::write(&path, bytes);
        assert!(result.is_ok(), "{}: {result:?}", path.display());
    }
}

/// Run the winner in this same clone, then take back only its additions.
fn capture(w: &World, verb: Verb) -> TestResult<Files> {
    let before = files(w)?;
    if matches!(verb, Verb::Plan(PlanVerb::Repin { .. })) {
        move_policy(w)?;
    }
    check(&w.request(verb), 0)?;
    let writes = additions(w, &before)?;
    assert!(!writes.is_empty());
    for path in writes.keys() {
        fs::remove_file(path)?;
    }
    assert_eq!(files(w)?, before);
    Ok(writes)
}

/// Any bytes added by the delayed writer, beyond the injected files.
fn delayed(w: &World, verb: Verb, step: Step, writes: &Files, exit: u8) -> TestResult<Files> {
    let mut expected = files(w)?;
    expected.extend(writes.clone());
    let mut request = w.request(verb);
    request.probe = inject;
    let _single = DELAYED.lock().map_err(|e| format!("request lock: {e}"))?;
    *INJECT.lock().map_err(|e| format!("probe lock: {e}"))? = Some((step, writes.clone()));
    let result = check(&request, exit);
    let pending = INJECT
        .lock()
        .map_err(|e| format!("probe lock: {e}"))?
        .take();
    assert!(
        pending.is_none(),
        "{:?} never reached {step:?}",
        request.verb
    );
    result?;
    additions(w, &expected)
}

fn stale(w: &World, verb: Verb, writes: &Files) -> TestResult {
    let extra = delayed(w, verb, Step::Locked, writes, 3)?;
    assert!(extra.is_empty(), "stale writer added {:?}", extra.keys());
    Ok(())
}

#[test]
fn competing_revisions_cannot_both_win_even_if_current_does_not_move() -> TestResult {
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let winner = capture(&w, revise(&old, REVISED))?;
    revision(&w, &winner, &old)?;
    stale(&w, revise(&old, OTHER), &winner)?;
    let next = parent(&w, REVISED)?;
    assert_ne!(next, old);
    // The other permutation is still legal. Only a fresh parent admits it.
    let before = files(&w)?;
    check(&w.request(revise(&old, OTHER)), 3)?;
    assert_eq!(files(&w)?, before);
    check(&w.request(revise(&next, OTHER)), 0)?;
    revision(&w, &additions(&w, &before)?, &next)?;
    assert_ne!(parent(&w, OTHER)?, next);
    Ok(())
}

#[test]
fn publication_never_replaces_an_occupied_revision_name() -> TestResult {
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let proposal = revise(&old, REVISED);
    let mut occupied = capture(&w, proposal.clone())?;
    revision(&w, &occupied, &old)?;
    for bytes in occupied.values_mut() {
        *bytes = b"another writer got here first".to_vec();
    }
    // After all guards pass, only create-new protects the destination.
    assert!(delayed(&w, proposal, Step::Rechecked, &occupied, 3)?.is_empty());
    Ok(())
}

fn close() -> Verb {
    Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: "closed".into(),
        note: Some("stop here".into()),
        ..SetStatus::default()
    }))
}

#[test]
fn close_blocks_revision_but_revision_does_not_block_close() -> TestResult {
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let proposal = revise(&old, REVISED);
    let closed = capture(&w, close())?;
    let (state_path, state_bytes) = closed
        .iter()
        .find(|(p, _)| p.to_string_lossy().contains("/state/"))
        .ok_or("no state file")?;
    let state: Value = serde_json::from_slice(state_bytes)?;
    assert_eq!(state["to"], "closed");
    stale(&w, proposal.clone(), &closed)?;
    // Replay in the other order from the same open state. Without a run
    // policy, administrative close does not depend on the chosen route.
    fs::remove_file(state_path)?;
    let revised = capture(&w, proposal)?;
    revision(&w, &revised, &old)?;
    let after_rev = delayed(&w, close(), Step::Locked, &revised, 0)?;
    let (_, after_bytes) = after_rev
        .iter()
        .find(|(p, _)| p.to_string_lossy().contains("/state/"))
        .ok_or("no state file after revision")?;
    let after_state: Value = serde_json::from_slice(after_bytes)?;
    assert_eq!(after_state["to"], "closed");
    Ok(())
}

#[test]
fn an_ambiguous_sidecar_cannot_prove_open_under_the_lock() -> TestResult {
    for bytes in [
        b"{".as_slice(),
        br#"{"schema":"writfold-run/1","run_id":"different","state":"open"}"#,
        br#"{"state":"closed","state":"open"}"#,
    ] {
        let w = planned()?;
        let old = parent(&w, ORIGINAL)?;
        let path = w.kb.join(format!("runs/{RUN}/writfold-run.json"));
        stale(
            &w,
            revise(&old, REVISED),
            &Files::from([(path, bytes.to_vec())]),
        )?;
    }
    Ok(())
}

fn splice() -> Verb {
    Verb::Plan(PlanVerb::Use {
        run: Some(RUN.into()),
        repo: None,
        template: "side".into(),
        again: false,
    })
}

#[test]
fn a_revision_rechecks_intervening_done_skip_and_splice() -> TestResult {
    for verb in [advance(), skip(), splice()] {
        let w = planned()?;
        let old = parent(&w, ORIGINAL)?;
        let winner = capture(&w, verb)?;
        stale(&w, revise(&old, REVISED), &winner)?;
    }
    Ok(())
}

#[test]
fn old_epoch_writes_stop_and_fresh_writes_name_the_same_current_revision() -> TestResult {
    for (verb, prefix, current) in [
        (advance(), "done-change.1~work", "change#1/check"),
        (skip(), "skip-change.1~work", "change#1/check"),
        (
            splice(),
            "splice-change.1~work~side.1.json",
            "change#1/work/side#1/only",
        ),
    ] {
        let w = planned()?;
        let old = parent(&w, ORIGINAL)?;
        let winner = capture(&w, revise(&old, REVISED))?;
        let route = revision(&w, &winner, &old)?;
        stale(&w, verb.clone(), &winner)?;
        assert_ne!(parent(&w, REVISED)?, old);
        let before = files(&w)?;
        let req = if matches!(verb, Verb::Plan(PlanVerb::Skip { .. })) {
            w.operator_request(verb)
        } else {
            w.request(verb)
        };
        let (text, exit) = w.run(&req)?;
        assert_eq!(exit, 0, "{text}");
        assert!(
            text.contains(&format!("step {current} [current]")),
            "{text}"
        );
        let new = additions(&w, &before)?;
        let (_, bytes) = new
            .iter()
            .find(|(p, _)| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".json"))
            })
            .ok_or(prefix)?;
        let event: Value = serde_json::from_slice(bytes)?;
        assert_eq!(event["schema"], "writfold-plan-event/2");
        assert_eq!(event["route"], route);
    }
    Ok(())
}

fn move_policy(w: &World) -> TestResult {
    fs::write(
        w.kb.join(".writfold/plans/required.toml"),
        "schema = \"writfold-plan-required/1\"\n",
    )?;
    Ok(())
}

#[test]
fn a_live_policy_change_alone_blocks_a_delayed_revision() -> TestResult {
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let before = files(&w)?;
    move_policy(&w)?;
    let moved = additions(&w, &before)?;
    fs::remove_file(w.kb.join(".writfold/plans/required.toml"))?;
    stale(&w, revise(&old, REVISED), &moved)
}

#[test]
fn a_repin_and_a_same_current_revision_each_invalidate_the_other_decision() -> TestResult {
    let repin = Verb::Plan(PlanVerb::Repin {
        run: Some(RUN.into()),
        repo: None,
        reason: "adopt required steps file".into(),
        by: "owner".into(),
        premise: None,
    });
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let repinned = capture(&w, repin.clone())?;
    assert_eq!(repinned.len(), 2, "required.toml and a pin");
    stale(&w, revise(&old, REVISED), &repinned)?;
    assert_ne!(parent(&w, ORIGINAL)?, old);
    let w = planned()?;
    let old = parent(&w, ORIGINAL)?;
    let winner = capture(&w, revise(&old, REVISED))?;
    move_policy(&w)?;
    stale(&w, repin, &winner)
}
