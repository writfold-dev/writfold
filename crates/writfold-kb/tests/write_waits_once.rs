//! A verb that writes waits for the index's write lock once, not once at
//! each opening (#1662), and says what it wrote when the index cannot show
//! it yet.
mod support;

use rusqlite::Connection;
use std::time::{Duration, Instant};
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::record::Ticket;

/// What the lock may add to a verb: one wait of half a second, and the
/// tenth the issue allows.
const MORE: Duration = Duration::from_millis(600);

fn ticket(w: &World, id: &str) -> TestResult<(String, Duration)> {
    let request = w.request(Verb::Write(Write::Ticket(Ticket {
        ticket: id.into(),
        title: "a ticket".into(),
        ..Ticket::default()
    })));
    let began = Instant::now();
    let (text, exit) = w.run(&request)?;
    assert!(exit == 0 || text.contains("index=behind"), "{exit} {text}");
    Ok((text, began.elapsed()))
}

fn verb_under_a_held_lock(behind: bool) -> TestResult {
    let w = world(&[])?;
    w.run(&w.request(Verb::IndexStatus))?;
    let (_, free) = ticket(&w, "T-1")?;
    w.run(&w.request(Verb::IndexStatus))?;
    if behind {
        std::fs::write(w.kb.join("note.md"), "a note\n")?;
        git(&w.kb, &["add", "-A"])?;
        git(&w.kb, &["commit", "-qm", "note"])?;
    }
    let holder = Connection::open(w.index()?)?;
    holder.execute_batch("BEGIN IMMEDIATE")?;
    let (text, held) = ticket(&w, "T-2")?;
    drop(holder);
    assert!(held < free + MORE, "free {free:?}, held {held:?}: {text}");
    assert!(text.contains("wrote "), "{text}");
    // With the index behind the answer names the file and shows no row (#1720).
    assert!(text.contains("t-2-a-ticket.md"), "{text}");
    Ok(())
}

#[test]
fn behind_a_held_lock_a_write_waits_once_with_a_fresh_index() -> TestResult {
    verb_under_a_held_lock(false)
}

#[test]
fn behind_a_held_lock_a_write_waits_once_with_an_index_behind() -> TestResult {
    verb_under_a_held_lock(true)
}
