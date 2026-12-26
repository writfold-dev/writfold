//! A gate's command contained (#456): `outputs` and `network` in a
//! definition, the sandbox they ask for, and the two doors. Through the
//! command line a gate is contained when it declares `outputs` and the
//! machine can, and otherwise runs as before with `contained = false` on
//! its receipt; through the agent's door it is contained or refused.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, world};
use writfold_core::native::run::Door;
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::contain::Contain;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(dir: &Path, id: &str, script: &str, extra: &str) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let argv = serde_json::to_string(&["sh", "-c", script, "gate", "{artifacts}"])?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n{extra}"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn run_as(w: &World, id: &str, contain: Contain) -> TestResult<(String, u8)> {
    w.run(&request_for(w, id, contain))
}

/// The refusal a call ends in, as text.
fn refused(w: &World, id: &str, contain: Contain) -> TestResult<String> {
    match writfold_kb::run(&request_for(w, id, contain)) {
        Err(error) => Ok(format!("{error:?}")),
        Ok(out) => Err(format!("not refused: {}", out.text).into()),
    }
}

fn request_for(w: &World, id: &str, contain: Contain) -> writfold_kb::Request {
    let mut request = w.request(Verb::Gate(GateVerb::Run {
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    }));
    request.now = Some(NOW + 60);
    request.contain = contain;
    request
}

fn agent(approved: bool) -> Contain {
    Contain {
        by: None,
        door: Door::Agent,
        approved,
        ..Contain::default()
    }
}

fn receipt(w: &World, id: &str) -> TestResult<serde_json::Value> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let path: PathBuf = (std::fs::read_dir(dir)?.flatten().map(|e| e.path()))
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}-")))
        })
        .ok_or(format!("no receipt for {id}"))?;
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

fn receipts(w: &World) -> usize {
    std::fs::read_dir(w.kb.join(format!("runs/{RUN}/gates"))).map_or(0, |d| d.count())
}

/// Writes into `out/` and `{artifacts}` work; a write to the tree, to
/// `.git` and to the KB does not.
const SCRIPT: &str = "echo a > out/x && echo b > \"$1/y\" && ! (echo c > nowrite) 2>/dev/null && ! (echo d > .git/nowrite) 2>/dev/null";

#[test]
fn the_command_line_contains_a_gate_that_declares_its_outputs() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    define(&w.kb, "boxed", SCRIPT, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "boxed", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    let r = receipt(&w, "boxed")?;
    assert_eq!(r["command"]["contained"], true, "{r}");
    assert_eq!(r["command"]["outputs"], serde_json::json!(["out"]));
    assert_eq!(r["command"]["network"], false);
    assert!(w.code.join("out/x").is_file());
    assert!(!w.code.join("nowrite").exists());
    Ok(())
}

#[test]
fn a_gate_without_outputs_runs_as_before_and_says_it_was_not_contained() -> TestResult {
    let w = world(&[])?;
    define(&w.kb, "open", "echo a > opened", "")?;
    let (text, exit) = run_as(&w, "open", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    let r = receipt(&w, "open")?;
    assert_eq!(r["command"]["contained"], false, "{r}");
    assert!(r["command"].get("outputs").is_none());
    assert!(w.code.join("opened").is_file());
    Ok(())
}

#[test]
fn the_agent_never_runs_a_gate_uncontained() -> TestResult {
    let w = world(&[])?;
    define(&w.kb, "open", "echo a > opened", "")?;
    let contain = agent(false);
    let undeclared = std::sync::Arc::clone(&contain.undeclared);
    let text = refused(&w, "open", contain)?;
    assert!(text.contains("declares no `outputs`"), "{text}");
    // The caller is told which refusal it was, not only in words (#1449).
    assert!(undeclared.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(receipts(&w), 0, "a refusal records nothing");
    assert!(!w.code.join("opened").exists());
    Ok(())
}

#[test]
fn the_network_needs_the_operators_approval_through_the_agent() -> TestResult {
    let w = world(&[])?;
    define(
        &w.kb,
        "net",
        "echo a > out/x",
        "outputs = [\"out\"]\nnetwork = \"allowed\"\n",
    )?;
    let text = refused(&w, "net", agent(false))?;
    assert!(
        text.contains("has not approved") || text.contains("not available"),
        "{text}"
    );
    assert_eq!(receipts(&w), 0);
    if writfold_runtime::contain::available() {
        let (text, exit) = run_as(&w, "net", agent(true))?;
        assert_eq!(exit, 0, "{text}");
        assert_eq!(receipt(&w, "net")?["command"]["network"], true);
    }
    Ok(())
}

#[test]
fn the_agent_runs_a_declared_gate_contained() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    define(&w.kb, "boxed", SCRIPT, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "boxed", agent(false))?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(receipt(&w, "boxed")?["command"]["contained"], true);
    Ok(())
}

/// #871: Esc could not end a gate's command. A stopped one is recorded, with
/// no outcome: it never meets anything.
#[test]
fn a_stopped_gate_ends_at_once_and_its_receipt_has_no_outcome() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    define(&w.kb, "slow", "echo began; sleep 50", "outputs = []\n")?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let asked = Contain {
        stop: Some(stop.clone()),
        ..agent(false)
    };
    let began = std::time::Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(700));
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let (text, exit) = run_as(&w, "slow", asked)?;
    assert!(began.elapsed().as_secs() < 25, "{:?}", began.elapsed());
    assert_ne!(exit, 0, "{text}");
    assert!(
        text.contains("stopped by the operator before it ended: the outcome is unknown"),
        "{text}"
    );
    let r = receipt(&w, "slow")?;
    assert_eq!(r["result"]["outcome"], "unknown", "{r}");
    assert_eq!(r["result"]["timed_out"], false, "{r}");
    Ok(())
}

#[test]
fn outputs_cannot_name_the_tree_its_parent_or_a_reserved_place() -> TestResult {
    let w = world(&[])?;
    for (bad, why) in [
        ("[\"/tmp\"]", "relative"),
        ("[\"../x\"]", ".."),
        ("[\".git/hooks\"]", ".git"),
        ("[\".writfold\"]", ".writfold"),
        ("[\"a\", \"a\"]", "twice"),
        ("[\".\"]", "the work tree itself"),
    ] {
        define(&w.kb, "bad", "true", &format!("outputs = {bad}\n"))?;
        let text = refused(&w, "bad", Contain::default())?;
        assert!(text.contains(why), "{bad} ({why}): {text}");
    }
    define(&w.kb, "bad", "true", "network = \"allowed\"\n")?;
    let text = refused(&w, "bad", Contain::default())?;
    assert!(text.contains("`network` needs `outputs`"), "{text}");
    define(&w.kb, "bad", "true", "outputs = []\nnetwork = \"yes\"\n")?;
    refused(&w, "bad", Contain::default())?;
    Ok(())
}

#[test]
fn what_a_gate_declares_is_part_of_its_definition_digest() -> TestResult {
    let w = world(&[])?;
    let mut digests = Vec::new();
    for extra in [
        "",
        "outputs = []\n",
        "outputs = [\"out\"]\n",
        "outputs = [\"out\"]\nnetwork = \"allowed\"\n",
    ] {
        define(&w.kb, "d", "true", extra)?;
        let (text, _) = run_as(&w, "d", Contain::default())?;
        let _ = text;
        let r = receipt(&w, "d")?;
        digests.push(
            r["definition"]["digest"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        );
        std::fs::remove_dir_all(w.kb.join(format!("runs/{RUN}/gates")))?;
    }
    for (i, a) in digests.iter().enumerate() {
        assert!(!a.is_empty());
        for b in &digests[..i] {
            assert_ne!(a, b);
        }
    }
    Ok(())
}

#[test]
fn verifying_a_declared_gate_reruns_it_contained_and_an_undeclared_one_is_refused_to_the_agent()
-> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    define(&w.kb, "boxed", SCRIPT, "outputs = [\"out\"]\n")?;
    define(&w.kb, "open", "true", "")?;
    for id in ["boxed", "open"] {
        let (text, exit) = run_as(&w, id, Contain::default())?;
        assert_eq!(exit, 0, "{text}");
    }
    let verify = |id: &str, contain: Contain| {
        let given = receipt_path(&w, id)?;
        let mut request = w.request(Verb::Gate(GateVerb::Verify {
            receipt: given,
            repo: None,
        }));
        request.now = Some(NOW + 120);
        request.contain = contain;
        TestResult::Ok(writfold_kb::run(&request))
    };
    let agreed = verify("boxed", agent(false))?.map_err(|e| format!("{e:?}"))?;
    assert!(agreed.text.contains("[agree]"), "{}", agreed.text);
    let refusal = verify("open", agent(false))?;
    assert!(
        refusal.is_err_and(|e| format!("{e:?}").contains("declares no `outputs`")),
        "an undeclared receipt is not re-run uncontained for the agent"
    );
    Ok(())
}

fn receipt_path(w: &World, id: &str) -> TestResult<String> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let path = (std::fs::read_dir(dir)?.flatten().map(|e| e.path()))
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}-")))
        })
        .ok_or(format!("no receipt for {id}"))?;
    Ok(path.strip_prefix(&w.kb)?.display().to_string())
}

#[test]
fn a_receipt_that_recorded_the_network_is_found_to_need_it_to_be_verified() -> TestResult {
    let w = world(&[])?;
    define(&w.kb, "plain", "true", "outputs = []\n")?;
    define(
        &w.kb,
        "net",
        "true",
        "outputs = []\nnetwork = \"allowed\"\n",
    )?;
    for id in ["plain", "net"] {
        let (text, exit) = run_as(&w, id, Contain::default())?;
        assert_eq!(exit, 0, "{text}");
    }
    let needs = |id: &str| -> TestResult<bool> {
        let given = receipt_path(&w, id)?;
        Ok(writfold_kb::gate::contain::receipt_declares_network(
            &w.kb, &w.base, &given,
        ))
    };
    assert!(needs("net")?);
    assert!(!needs("plain")?);
    assert!(!writfold_kb::gate::contain::receipt_declares_network(
        &w.kb,
        &w.base,
        "runs/nope/gates/none.json"
    ));
    Ok(())
}

/// An output that holds a submodule of the tree leaves the submodule's
/// `.git` read-only; a repository a build made there for itself is its own
/// to write (#1518).
#[test]
fn a_submodule_inside_an_output_keeps_its_git_directory() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    let git = |at: &Path, args: &[&str]| -> TestResult {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(at)
            .args(who)
            .args(args)
            .output()?;
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{args:?}: {said}");
        Ok(())
    };
    for name in ["out/sub", "out/clone"] {
        let at = w.code.join(name);
        std::fs::create_dir_all(&at)?;
        git(&at, &["init", "-q"])?;
        git(&at, &["commit", "-q", "--allow-empty", "-m", "one"])?;
    }
    git(&w.code, &["add", "out/sub"])?;
    git(&w.code, &["commit", "-q", "-m", "a submodule"])?;
    let script = "echo a > out/sub/built && echo b > out/clone/.git/made && \
        ! (echo c > out/sub/.git/made) 2>/dev/null && ! mv out/sub out/moved 2>/dev/null";
    define(&w.kb, "held", script, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "held", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert!(!w.code.join("out/sub/.git/made").exists());
    assert!(w.code.join("out/clone/.git/made").is_file());
    Ok(())
}

/// A file that is there can be an output, as a lock file is.
#[test]
fn an_existing_file_can_be_an_output() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    std::fs::write(w.code.join("made.lock"), "old\n")?;
    let script = "echo new > made.lock && ! (echo x > nowrite) 2>/dev/null";
    define(&w.kb, "locked", script, "outputs = [\"made.lock\"]\n")?;
    let (text, exit) = run_as(&w, "locked", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(std::fs::read_to_string(w.code.join("made.lock"))?, "new\n");
    Ok(())
}

/// A submodule that is not checked out keeps its folder: nothing is made in
/// it, and the rest of the output is written. Without its folder the gate
/// does not run.
#[test]
fn a_submodule_that_is_not_checked_out_keeps_its_folder() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    let commit = "160000,1111111111111111111111111111111111111111,out/sub";
    for args in [
        &["update-index", "--add", "--cacheinfo", commit][..],
        &["commit", "-q", "-m", "a submodule"],
    ] {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(&w.code)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()?;
        assert!(done.status.success(), "{args:?}");
    }
    std::fs::create_dir_all(w.code.join("out/sub"))?;
    let script =
        "echo a > out/x && ! mkdir out/sub/.git 2>/dev/null && ! mv out/sub out/moved 2>/dev/null";
    define(&w.kb, "empty", script, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "empty", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(std::fs::read_dir(w.code.join("out/sub"))?.count(), 0);
    std::fs::remove_dir(w.code.join("out/sub"))?;
    let (text, exit) = run_as(&w, "empty", Contain::default())?;
    assert_ne!(exit, 0, "{text}");
    assert!(!w.code.join("out/sub").exists());
    Ok(())
}
