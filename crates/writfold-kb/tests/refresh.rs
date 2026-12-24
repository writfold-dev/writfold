//! Index equals rebuild (design 8.3): seeded random sequences of create,
//! edit, delete, rename, alias change, duplicate ID, stage, commit, reset
//! and leave-dirty steps. After every step a read refreshes the index in
//! place (never a full rebuild), and `index verify` finds it equal, table by
//! table, to a rebuild of the same snapshot.
mod support;

use support::edits::{Rng, step, write};
use support::{TestResult, world};
use writfold_kb::Verb;

fn trailer(text: &str) -> String {
    text.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn index_equals_rebuild_across_random_edit_sequences() -> TestResult {
    let mut refreshed = 0;
    for seed in 1..=4u64 {
        let w = world(&[])?;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        w.run(&w.request(Verb::IndexStatus))?;
        let mut history = Vec::new();
        for n in 0..24 {
            history.push(step(&w, &mut rng, n)?);
            let (status, _) = w.run(&w.request(Verb::IndexStatus))?;
            let line = trailer(&status);
            if line.contains("index=rebuilt") {
                return Err(format!("seed {seed} {history:?}: a refresh rebuilt: {line}").into());
            }
            refreshed += usize::from(
                line.contains("index=refreshed:") && !line.contains("index=refreshed:0"),
            );
            let (verified, exit) = w.run(&w.request(Verb::IndexVerify))?;
            if exit == 1 || verified.contains("[differs]") || verified.contains("[failed]") {
                return Err(format!("seed {seed} after {history:?}:\n{verified}").into());
            }
            let (checked, exit) = w.run(&w.request(Verb::IndexCheck))?;
            if exit == 1 || checked.contains("[differs]") || checked.contains("[failed]") {
                return Err(format!("seed {seed} after {history:?}:\n{checked}").into());
            }
        }
    }
    assert!(refreshed > 40, "only {refreshed} steps re-derived files");
    Ok(())
}

#[test]
fn a_busy_index_answers_behind_and_partial() -> TestResult {
    let w = world(&[])?;
    w.run(&w.request(Verb::IndexStatus))?;
    let directory = w.kb.join(".git/writfold");
    let index = std::fs::read_dir(&directory)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.extension().is_some_and(|x| x == "sqlite"))
        .ok_or("index file")?;
    let holder = rusqlite::Connection::open(&index)?;
    holder.execute_batch("BEGIN IMMEDIATE; UPDATE meta SET value = value WHERE key = 'schema';")?;
    write(&w.kb, "notes/busy.md", "# Busy\n\nharbor-api\n")?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    let line = trailer(&text);
    assert!(
        line.contains("index=behind:1") && line.contains("coverage=partial"),
        "{line}"
    );
    assert!(
        !line.contains("dirty"),
        "a behind answer names the stored pin: {line}"
    );
    assert_eq!(exit, 2);
    holder.execute_batch("ROLLBACK;")?;
    let (text, _) = w.run(&w.request(Verb::IndexStatus))?;
    assert!(
        trailer(&text).contains("+dirty:1 index=refreshed:1"),
        "{text}"
    );
    Ok(())
}
