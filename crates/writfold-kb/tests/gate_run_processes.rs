//! `gate run` reuses immutable commit trees and SHA-256-verified index
//! listings across its before/after/answer looks, and shares one post-publish
//! status look in `answer` (#1760). Any index or HEAD change during the
//! command still invalidates the cache.
mod support;

use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_runtime::git::{commands_built, statuses_run};

const GATE_TRUE: &str = "\
schema = \"writfold-gate/1\"
id = \"noop\"
version = 1
class = \"mechanical\"
argv = [\"true\"]
timeout_seconds = 60
scope = [\".writfold/vocabulary/**\", \"inventory/**\"]
";

const GATE_ASSUME: &str = "\
schema = \"writfold-gate/1\"
id = \"mark\"
version = 1
class = \"mechanical\"
argv = [\"sh\", \"-c\", \"git update-index --assume-unchanged inventory/a.md && printf changed > inventory/a.md\"]
timeout_seconds = 60
scope = [\"inventory/**\"]
";

fn setup() -> TestResult<World> {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    std::fs::create_dir_all(w.kb.join("inventory"))?;
    std::fs::write(w.kb.join(".writfold/gates/noop.toml"), GATE_TRUE)?;
    std::fs::write(w.kb.join(".writfold/gates/mark.toml"), GATE_ASSUME)?;
    std::fs::write(w.kb.join("inventory/a.md"), "initial\n")?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "add gates and asset"])?;
    let (said, code) = w.run(&w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "lantern".into(),
            task: "gate-count".into(),
            mode: None,
            key: None,
        }),
        note: "start".into(),
        artifacts: Vec::new(),
    }))))?;
    assert_eq!(code, 0, "{said}");
    Ok(w)
}

#[test]
fn gate_run_caches_verified_tree_and_index_and_detects_index_changes() -> TestResult {
    let w = setup()?;
    // Warm the index so the measured run starts warm.
    let (warm, code) = w.run(&w.request(Verb::Gate(GateVerb::Status {
        run: None,
        repo: Some(w.kb.clone()),
    })))?;
    assert_eq!(code, 2, "{warm}");

    let before_cmds = commands_built();
    let before_statuses = statuses_run();
    let (said, code) = w.run(&w.request(Verb::Gate(GateVerb::Run {
        id: "noop".into(),
        run: None,
        repo: Some(w.kb.clone()),
        record: None,
        base: None,
    })))?;
    let cmds = commands_built() - before_cmds;
    let statuses = statuses_run() - before_statuses;
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("gate noop [satisfied]"), "{said}");
    // Before #1760 this ran 12 Git processes (3x ls-tree, 3x ls-files, 6x status).
    // Now ls-tree and ls-files each run once (verified by commit OID and index SHA-256)
    // and answer shares its post-publish status look.
    assert!(
        cmds <= 7,
        "expected at most 7 Git processes for a warm no-op gate run, got {cmds} (statuses={statuses})\n{said}"
    );
    assert!(
        statuses <= 5,
        "expected at most 5 Git status calls, got {statuses}\n{said}"
    );

    // Mutating `.git/index` (assume-unchanged + file edit) during the command MUST
    // invalidate the SHA-256-verified index cache and mark the gate unknown/moved.
    let (said_mark, code_mark) = w.run(&w.request(Verb::Gate(GateVerb::Run {
        id: "mark".into(),
        run: None,
        repo: Some(w.kb.clone()),
        record: None,
        base: None,
    })))?;
    assert_eq!(code_mark, 2, "{said_mark}");
    assert!(
        said_mark.contains("in-scope paths changed while the command ran"),
        "{said_mark}"
    );
    Ok(())
}
