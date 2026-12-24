//! A declared clone, a command with retained evidence, and a loop whose
//! nested template changes, forcing a new snapshot before the next splice.
use super::support::{NOW, TestResult, World, git, world};
use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use writfold_kb::gate::GateVerb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Step;
use writfold_kb::{Request, Verb};

pub const RUN: &str = "run-20261101T090000Z-a1b2c3";
pub const URL: &str = "https://example.invalid/org/demo-service.git";
pub const SPLICE: &str = "splice-fix.1~converge~attempt.2.json";
const CHILD: &str = "WRITFOLD_EXIT_CAPTURE_CHILD";
const STEP: &str = "WRITFOLD_EXIT_CAPTURE_STEP";
const OCCURRENCE: &str = "WRITFOLD_EXIT_CAPTURE_OCCURRENCE";
const FIXED: &str = r#"schema = "writfold-gate/1"
id = "fixed"
version = 1
class = "mechanical"
argv = ["sh", "-ec", "echo audit > $1/log; exit 1", "fixed", "{artifacts}"]
timeout_seconds = 30
scope = ["src/**"]
inputs = ["rules.txt"]
retain = ["log"]
premises = ["HBR-99", "HBR-101"]
"#;

pub fn run_dir(w: &World) -> PathBuf {
    w.kb.join("runs").join(RUN)
}

pub fn setup() -> TestResult<World> {
    let w = world(&[])?;
    git(&w.code, &["remote", "add", "origin", URL])?;
    let policy = w.kb.join(".writfold");
    for dir in ["repos", "gates", "plans"] {
        fs::create_dir_all(policy.join(dir))?;
    }
    fs::write(
        policy.join("repos/demo-service.toml"),
        format!("schema = \"writfold-repo/1\"\nname = \"demo-service\"\nurl = \"{URL}\"\n"),
    )?;
    let declarations = writfold_kb::declared::read(&w.kb)?;
    let [declared] = declarations.as_slice() else {
        return Err("expected one declaration".into());
    };
    assert_eq!(declared.name, "demo-service");
    assert_eq!(declared.url, URL);
    assert_eq!(
        writfold_kb::declared::remote_urls(&w.code.join(".git")),
        [URL]
    );
    fs::write(policy.join("gates/rules.txt"), "first\n")?;
    fs::write(policy.join("gates/fixed.toml"), FIXED)?;
    Ok(w)
}

pub fn execute(w: &World, verb: Verb, expected: u8) -> TestResult<String> {
    let (text, exit) = w.run(&w.request(verb))?;
    assert_eq!(exit, expected, "{text}");
    Ok(text)
}

pub fn gate(repo: &Path) -> Verb {
    Verb::Gate(GateVerb::Run {
        about: Vec::new(),
        id: "fixed".into(),
        run: Some(RUN.into()),
        repo: Some(repo.into()),
        record: None,
        base: None,
    })
}

pub fn again(repo: &Path) -> Verb {
    Verb::Plan(PlanVerb::Again {
        run: Some(RUN.into()),
        repo: Some(repo.into()),
    })
}

pub fn finish_body(w: &World) -> TestResult {
    for _ in 0..2 {
        let advance = PlanVerb::Advance {
            about: Vec::new(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        };
        execute(w, Verb::Plan(advance), 0)?;
    }
    Ok(())
}

pub fn looping() -> TestResult<World> {
    let w = setup()?;
    let template = |name: &str, step: &str| {
        fs::write(
            w.kb.join(format!(".writfold/plans/{name}.toml")),
            format!("schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\"{step}\"]\n"),
        )
    };
    template("fix", "converge: fixed loop=attempt max=2")?;
    template("attempt", "change: use=prep")?;
    template("prep", "inspect:")?;
    let set = PlanVerb::Set {
        template: Some("fix".into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    execute(&w, Verb::Plan(set), 0)?;
    finish_body(&w)?;
    template("prep", "inspect-again:")?;
    Ok(w)
}

/// Locked and Unlocked surround the whole batch. Other probes fire once
/// per file, including the helpers published before the target.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    step: Step,
    occurrence: usize,
}

pub fn cuts(files: usize) -> impl Iterator<Item = Cut> {
    Step::ALL.into_iter().flat_map(move |step| {
        let count = match step {
            Step::Locked | Step::Unlocked => 1,
            _ => files,
        };
        (1..=count).map(move |occurrence| Cut { step, occurrence })
    })
}

impl Cut {
    pub fn published(self, file: usize) -> bool {
        match self.step {
            Step::Locked => false,
            Step::Unlocked => true,
            Step::Published | Step::DirSynced => self.occurrence >= file,
            _ => self.occurrence > file,
        }
    }

    pub fn pending(self, file: usize) -> bool {
        self.occurrence == file
            && matches!(
                self.step,
                Step::TempWritten | Step::TempSynced | Step::Rechecked
            )
    }

    pub fn interrupt(self, w: &World, verb: &str) -> TestResult {
        let output = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "fixture::child",
                "--nocapture",
                "--test-threads",
                "1",
            ])
            .env(CHILD, verb)
            .env(STEP, self.step.name())
            .env(OCCURRENCE, self.occurrence.to_string())
            .current_dir(&w.base)
            .output()?;
        assert_eq!(
            output.status.signal(),
            Some(6),
            "{verb} {self:?}: {output:?}"
        );
        Ok(())
    }
}

fn abort_at(step: Step) {
    static HITS: AtomicUsize = AtomicUsize::new(0);
    if std::env::var(STEP).as_deref() == Ok(step.name()) {
        let hit = HITS.fetch_add(1, Ordering::SeqCst) + 1;
        if std::env::var(OCCURRENCE).ok() == Some(hit.to_string()) {
            std::process::abort();
        }
    }
}

#[test]
fn child() -> TestResult {
    let Ok(name) = std::env::var(CHILD) else {
        return Ok(());
    };
    let cwd = std::env::current_dir()?;
    let repo = cwd.join("demo-service");
    let verb = match name.as_str() {
        "gate" => gate(&repo),
        "again" => again(&repo),
        _ => return Err(name.into()),
    };
    writfold_kb::run(&Request {
        verb,
        kb: Some(cwd.join("kb")),
        cwd,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: abort_at,
        contain: Default::default(),
    })?;
    Ok(())
}
