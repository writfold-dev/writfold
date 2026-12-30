//! Kill and race tests of the adoption write (#327): the test binary
//! re-runs itself as a child that runs `plan repin --premise` and aborts at
//! each step of the write protocol. After every death the adoption file is
//! absent or whole and valid, leftovers are only dot-named `.tmp` files,
//! the done event keeps its bytes (its Git blob ID before and after), the
//! index equals a rebuild, and a rerun either writes the adoption or finds
//! nothing left to adopt. Another session's adoption landing between the
//! command's read and its lock is caught by the ordinal re-check: refused,
//! nothing written.
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::plan::adoption::{self, Adoption};
use writfold_kb::plan::{PlanVerb, Selection};
use writfold_kb::write::Step;
use writfold_kb::{Request, Verb};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const RECORD: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";
const DONE: &str = "plan/done-relies.1~decide.json";
const CHILD: &str = "WRITFOLD_KB_ADOPT_FAULT_CHILD";

fn request(kb: &Path, code: &Path, revision: &str) -> Request {
    Request {
        verb: Verb::Plan(PlanVerb::Repin {
            reason: "the edit keeps the finding".into(),
            by: "owner".into(),
            run: Some(RUN.into()),
            repo: Some(code.to_path_buf()),
            premise: Some(Selection {
                step: "relies#1/decide".into(),
                premise: "HBR-101".into(),
                revision: revision.into(),
            }),
        }),
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    }
}

fn abort_at(step: Step) {
    if std::env::var("WRITFOLD_KB_FAULT_STEP").ok().as_deref() == Some(step.name()) {
        std::process::abort();
    }
}

/// The child: one adoption that aborts at a step. Does nothing unless the
/// parent set the environment.
#[test]
fn child() -> TestResult {
    let (Ok(kb), Ok(code), Ok(rev)) = (
        std::env::var(CHILD),
        std::env::var("WRITFOLD_KB_ADOPT_CODE"),
        std::env::var("WRITFOLD_KB_ADOPT_REV"),
    ) else {
        return Ok(());
    };
    let mut req = request(&PathBuf::from(kb), &PathBuf::from(code), &rev);
    req.probe = abort_at;
    writfold_kb::run(&req)?;
    Ok(())
}

/// A done step relying on HBR-101, the record edited since; its new blob.
fn moved(w: &World) -> TestResult<String> {
    let plans = w.kb.join(".writfold/plans");
    std::fs::create_dir_all(&plans)?;
    std::fs::write(
        plans.join("relies.toml"),
        "schema = \"writfold-plan/1\"\nname = \"relies\"\nsteps = [\"decide: premise=HBR-101\", \"build:\"]\n",
    )?;
    for verb in [
        PlanVerb::Set {
            template: Some("relies".into()),
            from: None,
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
        PlanVerb::Advance {
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
    ] {
        let (text, exit) = w.run(&w.request(Verb::Plan(verb)))?;
        assert_eq!(exit, 0, "{text}");
    }
    let file = w.kb.join(RECORD);
    std::fs::write(
        &file,
        format!("{}\nA later finding.\n", std::fs::read_to_string(&file)?),
    )?;
    Ok(git(&w.kb, &["hash-object", RECORD])?.trim().to_owned())
}

/// The adoption files of the run, each checked to be whole and valid.
fn valid(kb: &Path) -> TestResult<Vec<Adoption>> {
    let dir = kb.join(format!("runs/{RUN}/plan/adoptions"));
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).into_iter().flatten() {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            assert!(name.ends_with(".tmp"), "{name}");
            continue;
        }
        let text = std::fs::read_to_string(dir.join(&name))?;
        out.push(adoption::parse(&text, RUN, &name).map_err(|why| format!("{name}: {why}"))?);
    }
    Ok(out)
}

fn done_blob(w: &World) -> TestResult<String> {
    let name = std::fs::read_dir(w.kb.join(format!("runs/{RUN}/plan")))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| n.starts_with("done-relies.1~decide") && n.ends_with(".json"))
        .ok_or("done-relies.1~decide*.json not found")?;
    git(&w.kb, &["hash-object", &format!("runs/{RUN}/plan/{name}")])
}

#[test]
fn every_fault_point_leaves_no_adoption_or_a_whole_one() -> TestResult {
    for step in Step::ALL {
        let w = world(&[])?;
        let now = moved(&w)?;
        let before = done_blob(&w)?;
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
            .env(CHILD, &w.kb)
            .env("WRITFOLD_KB_ADOPT_CODE", &w.code)
            .env("WRITFOLD_KB_ADOPT_REV", &now[..8])
            .env("WRITFOLD_KB_FAULT_STEP", step.name())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        assert!(!status.success(), "adopt at {} did not stop", step.name());
        let written = valid(&w.kb)?;
        let expected = matches!(step, Step::Published | Step::DirSynced | Step::Unlocked);
        assert_eq!(written.len() == 1, expected, "at {}", step.name());
        assert!(written.len() <= 1);
        assert_eq!(done_blob(&w)?, before, "the done event at {}", step.name());
        let (verify, exit) = w.run(&w.request(Verb::IndexVerify))?;
        assert!(exit == 0 && !verify.contains("unreadable"), "{verify}");
        let rerun = writfold_kb::run(&request(&w.kb, &w.code, &now[..8]));
        match (expected, rerun) {
            (false, Ok(answer)) => assert_eq!(answer.exit, 0, "{}", answer.text),
            (true, Err(e)) => assert!(e.to_string().contains("nothing to adopt"), "{e}"),
            (_, other) => {
                let got = other.map(|a| a.text).map_err(|e| e.to_string());
                return Err(format!("rerun after {}: {got:?}", step.name()).into());
            }
        }
        assert_eq!(valid(&w.kb)?.len(), 1);
        assert_eq!(done_blob(&w)?, before);
    }
    Ok(())
}

/// Files the probe publishes once, just after the lock is taken.
static INJECT: Mutex<Vec<(PathBuf, Vec<u8>)>> = Mutex::new(Vec::new());

fn inject(step: Step) {
    if step != Step::Locked {
        return;
    }
    let files = INJECT.lock().map(|mut i| std::mem::take(&mut *i));
    for (path, bytes) in files.unwrap_or_default() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, bytes);
    }
}

#[test]
fn an_adoption_landing_between_read_and_lock_refuses_the_second() -> TestResult {
    let w = world(&[])?;
    let now = moved(&w)?;
    let theirs = Adoption {
        path: String::new(),
        node: "relies#1/decide".into(),
        premise: "HBR-101".into(),
        ordinal: 1,
        done: format!("runs/{RUN}/{DONE}"),
        done_sha256: "sha256:00".into(),
        from: "00".into(),
        to_path: RECORD.into(),
        to: now.clone(),
        reason: "another session".into(),
        by: "agent".into(),
        recorded: "2026-11-11T00:00:00Z".into(),
        author: None,
    };
    let path = w.kb.join(format!(
        "runs/{RUN}/plan/adoptions/{}",
        adoption::name(&theirs)
    ));
    // The same name ours would take; the re-check under the lock refuses
    // before the create-new is tried.
    *INJECT.lock().map_err(|e| e.to_string())? = vec![(path, adoption::bytes(RUN, &theirs))];
    let mut req = request(&w.kb, &w.code, &now[..8]);
    req.probe = inject;
    let error = writfold_kb::run(&req)
        .err()
        .ok_or("the adoption was written")?;
    assert_eq!(error.exit_code(), 3, "{error}");
    let text = error.to_string();
    assert!(
        text.contains("the plan changed since this command read it (another adoption of HBR-101 on relies#1/decide took ordinal 1)"),
        "{text}"
    );
    let written = valid(&w.kb)?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].reason, "another session");
    Ok(())
}
