//! Many processes on one KB (#1218, #1221, #1226): writers that edit and
//! ask for what they just wrote, rebuilds, verifies and a reader that
//! keeps the index open, all at once. The criterion is counted work, not
//! time: every answer is right or says it is older than the tree, the
//! long-lived reader gets one answer per snapshot and no error, and at
//! the end the index equals a rebuild and is one file.
mod support;

use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use support::index::{index_files, integrity, leftovers};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::verbs::find::Filter;

const WRITERS: usize = 6;
const ROUNDS: usize = 5;

#[derive(Debug, Default)]
struct Count {
    right: usize,
    /// The answer is from before the edit and its trailer says so.
    older_and_said: usize,
    /// Refused because the KB kept moving (#1238): said, and not wrong.
    refused: usize,
    wrong: Vec<String>,
}

/// One writer: edit its own file, then ask for the word it just wrote.
fn writer(w: &World, n: usize) -> Count {
    let mut count = Count::default();
    for round in 0..ROUNDS {
        let token = format!("stressword{n}x{round}");
        let file = w.kb.join(format!("harbor/stress-{n}.md"));
        let text = format!("# Stress {n}\n\nThe word is {token}.\n");
        if let Err(error) = std::fs::write(&file, text) {
            count.wrong.push(format!("{token}: {error}"));
            continue;
        }
        let request = w.request(Verb::Find {
            text: token.clone(),
            filter: Filter::default(),
            signatures: false,
        });
        match w.run(&request) {
            Ok((text, _)) if text.contains(&format!("harbor/stress-{n}.md")) => count.right += 1,
            Ok((text, _)) if text.contains("index=behind:") => count.older_and_said += 1,
            Ok((text, exit)) => count.wrong.push(format!("{token}: exit {exit}: {text}")),
            Err(error) if error.to_string().contains("the KB kept changing") => count.refused += 1,
            Err(error) => count.wrong.push(format!("{token}: {error}")),
        }
    }
    count
}

type Seen = BTreeMap<String, BTreeSet<(i64, i64)>>;

/// A process that keeps one connection to the index for the whole run
/// and reads again and again: `(pin, files, bytes)` in one statement, so
/// each answer is one snapshot.
fn reader(w: &World, stop: &AtomicBool) -> TestResult<(usize, Seen)> {
    let conn = Connection::open(w.index()?)?;
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    let mut seen = Seen::new();
    let mut reads = 0;
    while !stop.load(Ordering::Relaxed) {
        let (pin, files, bytes): (String, i64, i64) = conn.query_row(
            "SELECT (SELECT value FROM meta WHERE key = 'pin'), count(*), sum(size) FROM files",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        seen.entry(pin).or_default().insert((files, bytes));
        reads += 1;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(integrity(&conn)?, "ok", "the file the reader held");
    Ok((reads, seen))
}

/// Rebuilds and a verify beside the writers: each must end without an
/// error of its own (a refusal because the KB moved is said).
fn others(w: &World) -> Vec<String> {
    let mut failed = Vec::new();
    for verb in [Verb::IndexRebuild, Verb::IndexVerify, Verb::IndexRebuild] {
        match w.run(&w.request(verb)) {
            Ok(_) => {}
            Err(error) if error.to_string().contains("the KB kept changing") => {}
            Err(error) => failed.push(error.to_string()),
        }
    }
    failed
}

#[test]
fn many_at_once_get_right_answers_or_say_they_are_older() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let stop = AtomicBool::new(false);
    let (counts, failed, read) = std::thread::scope(|scope| {
        let reading = scope.spawn(|| reader(&w, &stop).map_err(|e| e.to_string()));
        let writers: Vec<_> = (0..WRITERS)
            .map(|n| {
                let w = &w;
                scope.spawn(move || writer(w, n))
            })
            .collect();
        let other = scope.spawn(|| others(&w));
        let counts: Vec<Count> = writers.into_iter().filter_map(|t| t.join().ok()).collect();
        let failed = other.join().unwrap_or_else(|_| vec!["panicked".into()]);
        stop.store(true, Ordering::Relaxed);
        (counts, failed, reading.join())
    });
    let (reads, seen) = read.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
    let total = |pick: fn(&Count) -> usize| counts.iter().map(pick).sum::<usize>();
    let wrong: Vec<&String> = counts.iter().flat_map(|c| &c.wrong).collect();
    println!(
        "right={} older_and_said={} refused={} wrong={} reads={reads} snapshots={}",
        total(|c| c.right),
        total(|c| c.older_and_said),
        total(|c| c.refused),
        wrong.len(),
        seen.len()
    );
    assert_eq!(counts.len(), WRITERS, "a writer panicked");
    assert!(wrong.is_empty(), "wrong or failed answers: {wrong:#?}");
    assert_eq!(
        total(|c| c.right) + total(|c| c.older_and_said) + total(|c| c.refused),
        WRITERS * ROUNDS
    );
    assert!(total(|c| c.right) > 0, "no answer saw its own edit");
    assert!(failed.is_empty(), "a rebuild or verify failed: {failed:?}");
    assert!(reads > 0);
    let mixed: Vec<_> = seen
        .iter()
        .filter(|(_, answers)| answers.len() > 1)
        .collect();
    assert!(mixed.is_empty(), "one snapshot, two answers: {mixed:?}");
    // Quiet again: the index is one file, equal to a rebuild, nothing left.
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(index_files(&w)?.len(), 1);
    assert_eq!(leftovers(&w)?, Vec::<String>::new());
    Ok(())
}
