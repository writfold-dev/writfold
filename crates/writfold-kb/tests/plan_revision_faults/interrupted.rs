//! Kill the actual writer, including while the KB lock is held. A normal
//! failure of the child test must not count as reaching the kill point.
use super::{ORIGINAL, REVISED, RUN, additions, check, files, parent, planned, revise, revision};
use crate::support::{NOW, TestResult, World};
use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use writfold_kb::write::Step;
use writfold_kb::{Request, Verb};

const PARENT: &str = "WRITFOLD_REVISION_PARENT";
const FAULT: &str = "WRITFOLD_REVISION_FAULT";

fn abort_at(step: Step) {
    if std::env::var(FAULT).ok().as_deref() == Some(step.name()) {
        std::process::abort();
    }
}

#[test]
fn child() -> TestResult {
    let Ok(token) = std::env::var(PARENT) else {
        return Ok(());
    };
    let cwd = std::env::current_dir()?;
    let request = Request {
        verb: revise(&token, REVISED),
        kb: Some(cwd.join("kb")),
        cwd,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: abort_at,
        contain: Default::default(),
    };
    writfold_kb::run(&request)?;
    Err("did not reach fault point".into())
}

fn interrupt(w: &World, token: &str, step: Step) -> TestResult {
    let output = Command::new(std::env::current_exe()?)
        .current_dir(&w.base)
        .args([
            "--exact",
            "interrupted::child",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PARENT, token)
        .env(FAULT, step.name())
        .output()?;
    assert_eq!(
        output.status.signal(),
        Some(6),
        "expected SIGABRT at {step:?}: {output:?}"
    );
    Ok(())
}

#[test]
fn every_kill_point_leaves_the_original_route_or_one_complete_revision() -> TestResult {
    for step in Step::ALL {
        let w = planned()?;
        let original = parent(&w, ORIGINAL)?;
        let before = files(&w)?;
        interrupt(&w, &original, step)?;
        let published = matches!(step, Step::Published | Step::DirSynced | Step::Unlocked);
        let added = additions(&w, &before)?;
        let after = files(&w)?;
        if published {
            revision(&w, &added, &original)?;
            assert_ne!(parent(&w, REVISED)?, original, "{step:?}");
        } else {
            // Once the temporary has been written, only that file exists.
            assert_eq!(added.len(), usize::from(step != Step::Locked), "{step:?}");
            if let Some(path) = added.keys().next() {
                let plan = w.kb.join(format!("runs/{RUN}/plan"));
                let name = path.file_name().ok_or("temporary name")?.to_string_lossy();
                assert_eq!(path.parent(), Some(plan.as_path()));
                assert!(name.starts_with('.') && name.ends_with(".tmp"), "{name}");
            }
            assert_eq!(parent(&w, ORIGINAL)?, original, "{step:?}");
        }
        let (verify, exit) = w.run(&w.request(Verb::IndexVerify))?;
        assert!(
            exit == 0 && !verify.contains("unreadable"),
            "{step:?}: {verify}"
        );
        // A retry cannot append a second revision against the spent parent.
        let retry = w.request(revise(&original, REVISED));
        if published {
            check(&retry, 3)?;
            assert_eq!(files(&w)?, after, "{step:?}");
        } else {
            check(&retry, 0)?;
            let written = additions(&w, &after)?;
            revision(&w, &written, &original)?;
            // The fixed clock makes the retry's bytes reproducible.
            if let Some(staged) = added.values().next() {
                assert_eq!(written.values().next(), Some(staged), "{step:?}");
            }
        }
        assert_ne!(parent(&w, REVISED)?, original, "{step:?}");
    }
    Ok(())
}
