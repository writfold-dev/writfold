//! A gate call that a kill cut (#1542): after a resume it is cut, not
//! running, and its open attempt holds the session until the operator
//! answers. The refusal names the one step for a sitting with no operator;
//! an answer that reached Core's ledger and not the journal is read from
//! the ledger at the next resume. The operator's answer at a terminal, and
//! `open`, which needs a person at the terminal, are `cut_pty.py`'s.
use super::*;

/// A session whose gate call was killed after its intent, with Core's
/// ledger as `ledger` leaves it.
fn cut(name: &str, ledger: impl Fn(&Path) -> TestResult) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = gate_world(name)?;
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
    Ok((dir, kb, run))
}

/// The session resumed with `script`: what it said and its exit code.
fn resumed(kb: &Path, run: &str, script: &str) -> TestResult<(String, i32)> {
    put(&script_of(kb), script)?;
    agent(kb, run, "s-cut")
}

fn default_is(kb: &Path, value: u32) -> TestResult<bool> {
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    Ok(config.contains(&format!("DEFAULT_MS: u64 = {value}")))
}

/// The attempt is open and the receipt it names is gone: nothing settles it.
fn open_and_no_receipt(at: &Path) -> TestResult {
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
}

#[test]
fn a_cut_gate_call_whose_ledger_is_gone_holds_the_session_after_a_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    // The ledger is gone: the journal records a gate call it does not hold.
    // (Not in the gate model, which keeps its ledger.)
    let (_dir, kb, run) = cut("cut-gone", |at| Ok(std::fs::remove_file(at)?))?;
    let (said, code) = resumed(&kb, &run, CHANGE_SCRIPT)?;
    assert!(
        said.contains("attempts do not reconcile") && default_is(&kb, 5)?,
        "the ledger is gone: exit {code}\n{said}"
    );
    Ok(())
}

#[test]
fn a_cut_gate_call_with_an_open_attempt_holds_the_session_and_names_the_one_step() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    // The trace `spec/HarnessGate.mutant-CutIsRunning.cfg` finds: the call
    // has no outcome and a resume came after its intent, so it is cut, not
    // running, and its open attempt holds the session.
    let (_dir, kb, run) = cut("cut-open", open_and_no_receipt)?;
    let (said, code) = resumed(&kb, &run, CHANGE_SCRIPT)?;
    assert!(
        said.contains("attempts do not reconcile") && default_is(&kb, 5)?,
        "the attempt is open: exit {code}\n{said}"
    );
    // Which call, and the one step for a sitting with no operator: the
    // exact command, with this session's name.
    let drawn: String = said.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(drawn.contains("of gate quick, call 1 (run "), "{said}");
    assert!(drawn.contains("writfold --resume s-cut"), "{said}");
    Ok(())
}

#[test]
fn an_abandon_that_reached_only_the_ledger_is_settled_at_the_next_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = cut("cut-abandoned", open_and_no_receipt)?;
    // The trace `spec/HarnessGate.mutant-LedgerNotAsked.cfg` finds: the
    // operator's answer, as the program writes it to Core's ledger, and a
    // kill before the journal's own line.
    let ws = writfold_kb::workspace::discover(Some(&kb), &kb).map_err(|e| e.to_string())?;
    let ledger = writfold_kb::gate::attempts::read(&ws, &run);
    let attempt = ledger.attempts.first().ok_or("no attempt")?;
    writfold_kb::gate::attempts::resolve(&ws, &run, &attempt.id, None)?;
    let (first, code) = resumed(&kb, &run, CHANGE_SCRIPT)?;
    in_order(
        &first,
        &[
            "uncertain: call 1",
            "abandoned: call 1",
            "it is not run again",
        ],
    );
    assert!(
        !first.contains("attempts do not reconcile") && default_is(&kb, 6)?,
        "exit {code}\n{first}"
    );
    let block = "interrupted · its attempt was recorded as failed";
    assert!(
        first.contains(block) && !first.contains("changes unknown"),
        "{first}"
    );
    // The journal says it by itself from here on: the next resume does not
    // ask the ledger, and says nothing of the call as uncertain.
    std::fs::remove_file(ledger_of(&kb, &run))?;
    let go_on = r#"{"prompt": "Go on.", "turns": [["done"]]}"#;
    let (second, _) = resumed(&kb, &run, go_on)?;
    let journal = std::fs::read_to_string(journal_of(&kb, "s-cut"))?;
    assert_eq!(
        (
            times(&second, "uncertain: call "),
            times(&second, "abandoned: call "),
            times(&second, "changes unknown"),
            times(&journal, "{\"abandoned\":{\"call\":1}}"),
        ),
        (0, 0, 0, 1),
        "the second resume said:\n{second}\nand the journal holds:\n{journal}"
    );
    assert!(second.contains(block), "{second}");
    Ok(())
}
