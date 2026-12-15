//! ExitBinding (#429): stop a real writer at each occurrence of each
//! probe. Inspect published and staged bytes before any recovery command.
#[path = "exit_capture_faults/fixture.rs"]
mod fixture;
#[path = "exit_capture_faults/projection.rs"]
mod projection;
mod support;
#[path = "exit_capture_faults/unsupported.rs"]
mod unsupported;
#[path = "exit_capture_faults/wire.rs"]
mod wire;

use fixture::{RUN, SPLICE, URL, again, cuts, execute, finish_body, gate, looping, run_dir, setup};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use support::{TestResult, World, git};
use wire::{began, command, filings, helpers, repository_key, witnessed};
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;

// Count only the expected publications. Nothing in the run may be
// rewritten, and there is no separate key or witness file to recover.
type Files = BTreeMap<PathBuf, Vec<u8>>;

fn files(dir: &Path) -> TestResult<Files> {
    let mut found = Files::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(files(&path)?);
        } else {
            found.insert(path.clone(), fs::read(path)?);
        }
    }
    Ok(found)
}

fn unchanged(before: &Files) -> TestResult {
    for (path, bytes) in before {
        assert_eq!(&fs::read(path)?, bytes, "{path:?}");
    }
    Ok(())
}

fn verify(w: &World) -> TestResult {
    let text = execute(w, Verb::IndexVerify, 0)?;
    assert!(!text.contains("unreadable"), "{text}");
    Ok(())
}

fn staged(after: &Files, expected: &Path) -> TestResult<PathBuf> {
    let mut temps = after
        .keys()
        .filter(|p| p.extension().is_some_and(|e| e == "tmp"));
    let path = temps.next().ok_or("missing temporary")?;
    assert!(temps.next().is_none());
    assert_eq!(path.parent(), Some(expected));
    assert!(
        path.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    );
    Ok(path.clone())
}

#[test]
fn gate_run_publishes_the_key_with_the_receipt_or_no_receipt() -> TestResult {
    let mut samples = Vec::new();
    for cut in cuts(2) {
        let w = setup()?;
        let dir = run_dir(&w);
        let before = files(&dir)?;
        cut.interrupt(&w, "gate")?;
        let after = files(&dir)?;
        unchanged(&before)?;
        let retained = cut.published(1);
        let published = cut.published(2);
        assert_eq!(
            after.len(),
            before.len()
                + usize::from(retained || cut.pending(1))
                + usize::from(published || cut.pending(2)),
            "{cut:?}"
        );
        if retained || cut.pending(1) {
            let logs = files(&dir.join("evidence"))?;
            let path = logs.keys().next().ok_or("no retained log")?;
            assert_eq!(path.file_name().is_some_and(|n| n == "log"), retained);
            assert_eq!(fs::read(path)?, b"audit\n");
        }
        let paths = filings(&w)?;
        assert_eq!(paths.len(), usize::from(published), "{cut:?}");
        if cut.pending(2) {
            samples.push(command(&staged(&after, &dir.join("gates"))?)?);
        }
        for path in paths {
            samples.push(command(&w.kb.join(path))?);
        }
        verify(&w)?;
        execute(&w, gate(&w.code), 2)?;
        unchanged(&after)?;
        let retry = filings(&w)?;
        assert_eq!(retry.len(), usize::from(published) + 1, "{cut:?}");
        samples.push(command(&w.kb.join(retry.last().ok_or("no retry")?))?);
    }
    // Exercise the entire crash matrix even on the pre-binding writer.
    let key = repository_key(samples.first().ok_or("no receipts")?)?;
    for sample in &samples {
        assert_eq!(repository_key(sample)?, key);
    }
    Ok(())
}

#[test]
fn plan_again_publishes_the_witness_with_the_splice_or_no_splice() -> TestResult {
    let mut samples = Vec::new();
    for cut in cuts(3) {
        let w = looping()?;
        execute(&w, gate(&w.code), 2)?;
        let evidence = filings(&w)?.pop().ok_or("missing receipt")?;
        let receipt = command(&w.kb.join(&evidence))?;
        let dir = run_dir(&w);
        let before = files(&dir)?;
        let plan = dir.join("plan");
        let splice = plan.join(SPLICE);
        cut.interrupt(&w, "again")?;
        let after = files(&dir)?;
        unchanged(&before)?;
        let published = cut.published(3);
        helpers(&w, cut.published(1), cut.published(2), published)?;
        let count = (1..=3)
            .filter(|&i| cut.published(i) || cut.pending(i))
            .count();
        assert_eq!(after.len(), before.len() + count, "{cut:?}");
        if cut.pending(3) {
            samples.push((
                began(&w, &staged(&after, &plan)?, &evidence)?,
                receipt.clone(),
            ));
        }
        if published {
            samples.push((began(&w, &splice, &evidence)?, receipt.clone()));
        }
        verify(&w)?;
        if !published {
            execute(&w, again(&w.code), 0)?;
        }
        helpers(&w, true, true, true)?;
        samples.push((began(&w, &splice, &evidence)?, receipt));
        let status = execute(
            &w,
            Verb::Plan(PlanVerb::Status {
                gates: false,
                run: Some(RUN.into()),
                repo: Some(w.code.clone()),
            }),
            0,
        )?;
        assert!(
            status.contains(&format!("began: after fixed failed ({evidence})")),
            "{status}"
        );
        unchanged(&after)?;
    }
    assert!(!samples.is_empty());
    for (item, receipt) in &samples {
        witnessed(item, receipt)?;
    }
    Ok(())
}

#[test]
fn a_legacy_shape_is_not_backfilled_and_does_not_block_or_extend_a_round() -> TestResult {
    let w = looping()?;
    // No exact remote when the command runs. Restore it before judgment:
    // the old /1 filing is still selected but cannot acquire a key later.
    let other = URL.trim_end_matches(".git");
    git(&w.code, &["remote", "set-url", "origin", other])?;
    execute(&w, gate(&w.code), 2)?;
    let evidence = filings(&w)?.pop().ok_or("missing receipt")?;
    let receipt = command(&w.kb.join(&evidence))?;
    assert!(receipt["subject"].get("repository_key").is_none());
    let before = files(&run_dir(&w))?;
    git(&w.code, &["remote", "set-url", "origin", URL])?;
    execute(&w, again(&w.code), 0)?;
    let splice = run_dir(&w).join("plan").join(SPLICE);
    let item = began(&w, &splice, &evidence)?;
    assert!(item.get("witness").is_none(), "{item}");
    unchanged(&before)?;
    let recorded = files(&run_dir(&w))?;
    finish_body(&w)?;
    let error = writfold_kb::run(&w.request(again(&w.code)))
        .err()
        .ok_or("permitted a third round")?;
    assert_eq!(error.exit_code(), 3);
    assert!(
        error.to_string().contains("has used its 2 rounds"),
        "{error}"
    );
    helpers(&w, true, true, true)?;
    unchanged(&recorded)?;
    wire::v1_readers(
        receipt,
        wire::read(&splice, "writfold-plan-event/1")?,
        &evidence,
    )
}

/// Step::Locked is after judgment but before publication. A different,
/// valid receipt at the selected path must not supply the witness.
#[test]
fn replacing_the_filing_at_lock_does_not_replace_the_judged_pin() -> TestResult {
    use std::sync::Mutex;
    use writfold_kb::write::Step;
    // Only this test installs `replace` as its request-local probe.
    static REPLACE: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
    fn replace(step: Step) {
        if step == Step::Locked
            && let Ok(mut next) = REPLACE.lock()
            && let Some((from, to)) = next.take()
        {
            assert!(fs::rename(from, to).is_ok());
        }
    }
    let w = looping()?;
    execute(&w, gate(&w.code), 2)?;
    execute(&w, gate(&w.code), 2)?;
    let paths = filings(&w)?;
    let [old, current] = paths.as_slice() else {
        return Err("expected two filings".into());
    };
    let replacement = command(&w.kb.join(old))?;
    let judged = command(&w.kb.join(current))?;
    assert_ne!(replacement["digest"], judged["digest"]);
    *REPLACE
        .lock()
        .map_err(|e| format!("replacement lock: {e}"))? =
        Some((w.kb.join(old), w.kb.join(current)));
    let mut request = w.request(again(&w.code));
    request.probe = replace;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(filings(&w)?, std::slice::from_ref(current));
    assert_eq!(command(&w.kb.join(current))?, replacement);
    let item = began(&w, &run_dir(&w).join("plan").join(SPLICE), current)?;
    witnessed(&item, &judged)
}
