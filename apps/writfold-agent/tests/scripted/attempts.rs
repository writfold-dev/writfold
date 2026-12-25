//! Attempts at a gate counted outside the process (#456): Core's ledger
//! records each `kb gate run` before it runs; a session killed between the
//! gate's receipt and its own record of completion resumes with the call
//! reconciled to that receipt and never run again; attempts that do not
//! reconcile refuse the calls that change something and nothing else.
use super::*;

const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"quick\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"inventory/**\"]\noutputs = []\n";

const GATE_SCRIPT: &str = r#"{"prompt": "Run the quick gate.",
 "turns": [
  [{"call": {"tool": "kb", "kind": "kb", "subject": "gate run quick"}}],
  ["done"]
 ]}"#;

fn gate_world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    put(&kb.join(".writfold/gates/quick.toml"), GATE)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "gate"])?;
    put(&script_of(&kb), GATE_SCRIPT)?;
    Ok((dir, kb, run))
}

fn ledger_of(kb: &Path, run: &str) -> PathBuf {
    kb.join(".git/writfold/attempts")
        .join(format!("{run}.jsonl"))
}

#[test]
fn a_gate_call_is_counted_by_core_and_a_kill_after_the_receipt_reconciles_on_resume() -> TestResult
{
    // The gate runs contained through the agent, or not at all.
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = gate_world("attempts-kill")?;
    let (said, code) = agent(&kb, &run, "s-att")?;
    assert_eq!(code, 0, "{said}");
    let ledger =
        std::fs::read_to_string(ledger_of(&kb, &run)).map_err(|e| format!("{e}\n{said}"))?;
    assert!(ledger.contains("\"by\":\"s-att:"), "{ledger}");
    assert!(ledger.contains("\"closed\""), "{ledger}");
    // The crash: the receipt is filed and the attempt closed, but the
    // journal ends right after the call's intent, and Core's closing never
    // reached the ledger.
    let at = journal_of(&kb, "s-att");
    let whole = std::fs::read_to_string(&at)?;
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    let open: Vec<&str> = ledger
        .lines()
        .filter(|l| !l.contains("\"closed\""))
        .collect();
    std::fs::write(ledger_of(&kb, &run), open.join("\n") + "\n")?;
    put(
        &script_of(&kb),
        r#"{"prompt": "Go on.", "turns": [["done"]]}"#,
    )?;
    let (said, code) = agent(&kb, &run, "s-att")?;
    assert_eq!(code, 0, "{said}");
    in_order(
        &said,
        &[
            "resumed ",
            "uncertain: call ",
            "reconciled: call ",
            "it is not run again",
        ],
    );
    let after = std::fs::read_to_string(&at)?;
    assert!(after.contains("\"reconciled\""), "{after}");
    let gates: Vec<_> = std::fs::read_dir(kb.join(format!("runs/{run}/gates")))
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert_eq!(gates.len(), 1, "the gate ran again: {gates:?}");
    let healed = std::fs::read_to_string(ledger_of(&kb, &run))?;
    assert!(healed.contains("\"reconciled\":true"), "{healed}");
    Ok(())
}

/// How often `needle` stands in `text`.
fn times(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

#[test]
fn a_call_one_resume_reconciled_is_settled_for_the_next_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = gate_world("attempts-twice")?;
    let (said, code) = agent(&kb, &run, "s-two")?;
    assert_eq!(code, 0, "{said}");
    // The kill, as above: the journal ends right after the call's intent.
    let at = journal_of(&kb, "s-two");
    let whole = std::fs::read_to_string(&at)?;
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    put(
        &script_of(&kb),
        r#"{"prompt": "Go on.", "turns": [["done"]]}"#,
    )?;
    let (first, code) = agent(&kb, &run, "s-two")?;
    assert_eq!(code, 0, "{first}");
    assert_eq!(times(&first, "reconciled: call "), 1, "{first}");
    // Its block says what its gate filed, not that its changes are unknown.
    let block = "interrupted · its gate filed";
    assert_eq!(
        (times(&first, block), times(&first, "changes unknown")),
        (1, 0),
        "{first}"
    );
    // The second resume: the call was settled by the first.
    let (second, code) = agent(&kb, &run, "s-two")?;
    assert_eq!(code, 0, "{second}");
    let journal = std::fs::read_to_string(&at)?;
    assert_eq!(
        (
            times(&second, "uncertain: call "),
            times(&second, "reconciled: call "),
            times(&journal, "{\"reconciled\""),
        ),
        (0, 0, 1),
        "the first resume said:\n{first}\nthe second resume said:\n{second}\nand the journal holds:\n{journal}"
    );
    // What the first resume found is still read: the same receipt.
    assert_eq!(
        (times(&second, block), times(&second, "changes unknown")),
        (1, 0),
        "{second}"
    );
    Ok(())
}

#[test]
fn a_reconciled_call_stays_reconciled_when_the_ledger_is_torn_afterwards() -> TestResult {
    // The trace the gate model finds when a resume forgets what an earlier
    // one settled (#1539; the model's change is #1538): the first resume
    // reconciles, a second kill tears the ledger's last line, and the
    // second resume must still name the receipt.
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = gate_world("attempts-torn")?;
    let (said, code) = agent(&kb, &run, "s-torn")?;
    assert_eq!(code, 0, "{said}");
    let at = journal_of(&kb, "s-torn");
    let whole = std::fs::read_to_string(&at)?;
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    put(
        &script_of(&kb),
        r#"{"prompt": "Go on.", "turns": [["done"]]}"#,
    )?;
    let (first, code) = agent(&kb, &run, "s-torn")?;
    assert_eq!(code, 0, "{first}");
    let named = first
        .lines()
        .find_map(|line| line.strip_prefix("reconciled: call 1 filed "))
        .and_then(|rest| rest.split(';').next())
        .ok_or(format!("nothing was reconciled\n{first}"))?
        .to_owned();
    // The second kill: the ledger's last line is left half written.
    let ledger = std::fs::read(ledger_of(&kb, &run))?;
    let whole_lines = ledger.strip_suffix(b"\n").unwrap_or(&ledger);
    let last = (whole_lines.iter().rposition(|byte| *byte == b'\n')).map_or(0, |at| at + 1);
    let half = last + (whole_lines.len() - last) / 2;
    std::fs::write(ledger_of(&kb, &run), &ledger[..half])?;
    let (second, _) = agent(&kb, &run, "s-torn")?;
    let journal = std::fs::read_to_string(&at)?;
    // The receipt the first resume named is the one the second reads, in
    // the call's block; the ledger is not asked about the call again.
    let drawn: String = second.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        drawn.contains(&format!("interrupted · its gate filed {named}")),
        "the second resume said:\n{second}"
    );
    assert_eq!(
        (
            times(&second, "uncertain: call "),
            times(&second, "changes unknown"),
            times(&journal, "{\"reconciled\""),
        ),
        (0, 0, 1),
        "the second resume said:\n{second}\nand the journal holds:\n{journal}"
    );
    Ok(())
}

/// A session whose gate call was killed after its intent, with Core's
/// ledger as `ledger` leaves it; then resumed with a script that reads a
/// file and changes it. What the resume said, its exit code, and whether
/// the file was changed.
fn cut_then_change(
    name: &str,
    ledger: impl Fn(&Path) -> TestResult,
) -> TestResult<(String, i32, bool)> {
    let (_dir, kb, run) = gate_world(name)?;
    let (said, code) = agent(&kb, &run, "s-cut")?;
    assert_eq!(code, 0, "{said}");
    let at = journal_of(&kb, "s-cut");
    let whole = std::fs::read_to_string(&at)?;
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    ledger(&ledger_of(&kb, &run))?;
    put(&script_of(&kb), CHANGE_SCRIPT)?;
    let (said, code) = agent(&kb, &run, "s-cut")?;
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    Ok((said, code, config.contains("DEFAULT_MS: u64 = 6")))
}

#[test]
fn a_cut_gate_call_whose_ledger_is_gone_holds_the_session_after_a_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    // The ledger is gone: the journal records a gate call it does not hold.
    let (said, code, changed) = cut_then_change("cut-gone", |at| Ok(std::fs::remove_file(at)?))?;
    assert!(
        said.contains("attempts do not reconcile") && !changed,
        "the ledger is gone: exit {code}, the file was changed: {changed}\n{said}"
    );
    Ok(())
}

#[test]
fn a_cut_gate_call_with_an_open_attempt_holds_the_session_after_a_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    // The attempt is open and the receipt it names is gone: nothing settles it.
    let (said, code, changed) = cut_then_change("cut-open", |at| {
        let ledger = std::fs::read_to_string(at)?;
        let open: Vec<&str> = (ledger.lines())
            .filter(|l| !l.contains("\"closed\""))
            .collect();
        for receipt in std::fs::read_dir(at.ancestors().nth(4).ok_or("no kb")?.join("runs"))?
            .flatten()
            .flat_map(|run| {
                std::fs::read_dir(run.path().join("gates"))
                    .into_iter()
                    .flatten()
            })
            .flatten()
        {
            std::fs::remove_file(receipt.path())?;
        }
        Ok(std::fs::write(at, open.join("\n") + "\n")?)
    })?;
    assert!(
        said.contains("attempts do not reconcile") && !changed,
        "the attempt is open: exit {code}, the file was changed: {changed}\n{said}"
    );
    Ok(())
}

#[test]
fn a_call_no_resume_could_settle_is_said_at_every_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = gate_world("attempts-open")?;
    let (said, code) = agent(&kb, &run, "s-open")?;
    assert_eq!(code, 0, "{said}");
    // The kill, and Core's ledger is gone with it: nothing names a receipt.
    let at = journal_of(&kb, "s-open");
    let whole = std::fs::read_to_string(&at)?;
    let cut = whole
        .lines()
        .position(|line| line.contains("\"intent\""))
        .ok_or("no intent line")?;
    let kept: Vec<&str> = whole.lines().take(cut + 1).collect();
    std::fs::write(&at, kept.join("\n") + "\n")?;
    std::fs::remove_file(ledger_of(&kb, &run))?;
    put(
        &script_of(&kb),
        r#"{"prompt": "Go on.", "turns": [["done"]]}"#,
    )?;
    for sitting in ["the first resume", "the second resume"] {
        let (said, _) = agent(&kb, &run, "s-open")?;
        assert_eq!(
            (
                times(&said, "uncertain: call "),
                times(&said, "reconciled: call "),
                times(&said, "interrupted · changes unknown"),
            ),
            (1, 0, 1),
            "{sitting} said:\n{said}"
        );
    }
    let journal = std::fs::read_to_string(&at)?;
    assert_eq!(times(&journal, "{\"reconciled\""), 0, "{journal}");
    Ok(())
}

const CHANGE_SCRIPT: &str = r#"{"prompt": "Set the default to 6.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
  ["done"]
 ]}"#;

#[test]
fn attempts_that_do_not_reconcile_refuse_what_changes_something_and_nothing_else() -> TestResult {
    let (_dir, kb, run) = gate_world("attempts-held")?;
    // An attempt this session began and nothing closed, with no receipt.
    put(
        &ledger_of(&kb, &run),
        "{\"attempt\":\"quick-1\",\"gate\":\"quick\",\"repo\":\"r\",\"pid\":1,\"by\":\"s-held:9\",\"receipt\":\"runs/none/gates/quick-1.json\"}\n",
    )?;
    put(&script_of(&kb), CHANGE_SCRIPT)?;
    let (said, _) = agent(&kb, &run, "s-held")?;
    assert!(
        said.contains("attempts do not reconcile: attempt quick-1 of gate quick"),
        "{said}"
    );
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(
        config.contains("DEFAULT_MS: u64 = 5"),
        "the edit ran\n{said}"
    );
    // Reads and read-only kb verbs ran.
    let journal = std::fs::read_to_string(journal_of(&kb, "s-held"))?;
    assert!(journal.contains("\"subject\":\"find config\""), "{journal}");
    assert!(
        journal.contains("\"subject\":\"src/config.rs\""),
        "{journal}"
    );
    // Another session's open attempt does not hold this one.
    put(
        &ledger_of(&kb, &run),
        "{\"attempt\":\"quick-1\",\"gate\":\"quick\",\"repo\":\"r\",\"pid\":1,\"by\":\"s-other:9\",\"receipt\":\"runs/none/gates/quick-1.json\"}\n",
    )?;
    let (said, _) = agent(&kb, &run, "s-free")?;
    assert!(!said.contains("attempts do not reconcile"), "{said}");
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 6"), "{said}");
    Ok(())
}
