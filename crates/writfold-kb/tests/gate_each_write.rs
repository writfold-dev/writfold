//! Sound KB-subject gate under `commit = "each-write"` (#1859):
//! running a mechanical gate whose subject is the KB itself executes in an
//! isolated detached checkout of the pre-command commit, so concurrent
//! `each-write` commits landing on the KB branch during the gate command
//! cannot contaminate what the command saw or spuriously flip the outcome
//! to `unknown`.
mod support;

use std::fs;
use std::path::Path;
use std::process::Command;
use support::{NOW, TestResult};
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::{Request, Verb};

fn git(at: &Path, args: &[&str]) -> TestResult<String> {
    let out = Command::new("git")
        .current_dir(at)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn run_kb(kb: &Path, verb: Verb) -> TestResult<writfold_kb::emit::Output> {
    let req = Request {
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        verb,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    Ok(writfold_kb::run(&req)?)
}

fn setup_each_write_kb(dir: &Path, probe_out: &Path) -> TestResult<std::path::PathBuf> {
    let kb = dir.join("kb");
    fs::create_dir_all(kb.join(".writfold/gates"))?;
    fs::create_dir_all(kb.join("docs"))?;
    fs::create_dir_all(kb.join("inventory/assets"))?;
    fs::write(
        kb.join(".writfold/kb.toml"),
        "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"never\"\n",
    )?;
    fs::write(kb.join("docs/a.md"), "before\n")?;
    git(&kb, &["init", "-q", "-b", "main"])?;
    git(&kb, &["config", "user.name", "t"])?;
    git(&kb, &["config", "user.email", "t@example.invalid"])?;

    let live = kb.display().to_string();
    let script = format!(
        "set -eu\n\
         seen=$(git rev-parse HEAD)\n\
         printf '%s' \"$seen\" > '{}'\n\
         git -C '{}' commit -q --allow-empty -m 'concurrent writer'\n\
         after=$(git rev-parse HEAD)\n\
         test \"$seen\" = \"$after\"\n\
         grep -q '^before$' docs/a.md\n",
        probe_out.display(),
        live
    );
    fs::write(
        kb.join(".writfold/gates/concurrent.toml"),
        format!(
            "schema = \"writfold-gate/1\"\nid = \"concurrent\"\nversion = 1\n\
             class = \"mechanical\"\ntimeout_seconds = 30\nscope = [\"docs/**\"]\n\
             argv = [\"sh\", \"-c\", {}]\naccept = [\"satisfied\"]\n",
            serde_json::to_string(&script)?
        ),
    )?;
    fs::write(
        kb.join(".writfold/gates/mutates.toml"),
        "schema = \"writfold-gate/1\"\nid = \"mutates\"\nversion = 1\n\
         class = \"mechanical\"\ntimeout_seconds = 30\nscope = [\"docs/**\"]\n\
         argv = [\"sh\", \"-c\", \"echo changed >> docs/a.md\"]\naccept = [\"satisfied\"]\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "init"])?;
    Ok(kb)
}

#[test]
fn concurrent_each_write_commit_does_not_taint_kb_subject_gate() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("gate-each-write")?;
    let probe_out = dir.join("seen-head.txt");
    let kb = setup_each_write_kb(&dir, &probe_out)?;

    let started = run_kb(
        &kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: None,
            new_run: Some(NewRun {
                project: "demo".into(),
                task: "t".into(),
                mode: None,
                key: None,
            }),
            note: "start".into(),
            artifacts: Vec::new(),
        })),
    )?;
    assert_eq!(started.exit, 0, "{}", started.text);

    let pre_head = git(&kb, &["rev-parse", "HEAD"])?;
    let gate_out = run_kb(
        &kb,
        Verb::Gate(GateVerb::Run {
            id: "concurrent".into(),
            run: None,
            repo: None,
            record: None,
            base: None,
        }),
    )?;
    assert_eq!(gate_out.exit, 0, "{}", gate_out.text);
    assert!(gate_out.text.contains("[satisfied]"), "{}", gate_out.text);
    assert_eq!(fs::read_to_string(&probe_out)?, pre_head);
    assert_ne!(git(&kb, &["rev-parse", "HEAD"])?, pre_head);

    let bad = run_kb(
        &kb,
        Verb::Gate(GateVerb::Run {
            id: "mutates".into(),
            run: None,
            repo: None,
            record: None,
            base: None,
        }),
    )?;
    assert_eq!(bad.exit, 2, "{}", bad.text);
    assert!(bad.text.contains("in-scope paths changed"), "{}", bad.text);
    Ok(())
}
