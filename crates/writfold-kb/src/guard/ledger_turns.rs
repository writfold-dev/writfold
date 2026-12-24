//! Turns and rewinds in the session ledger (#1193, RFC
//! 2026-11-27-session-ledger). A `mark` line opens a turn and a `rewind`
//! line goes back to one; which lines it takes back is the kernel
//! [`writfold_core::guard::rewind`]. This module is file IO, tested.
//!
//! An older binary reads neither line: it reads the ledger as partial and
//! goes on, so it credits no more than it did.
use super::ledger::{self, Line, SCHEMA};
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::guard::rewind::{Step, held, named};

/// One actor's line in the order of the file: what it is to a rewind, and
/// for a line that may be credit, its place among [`ledger::Read::lines`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Turn {
    pub actor: String,
    pub step: Step,
    pub line: Option<usize>,
}

/// A `mark` or `rewind` line as parsed; `None` for any other.
pub(crate) fn parse(v: &Value) -> Option<Turn> {
    if v["schema"] != SCHEMA {
        return None;
    }
    let step = match v["event"].as_str()? {
        "mark" => Step::Mark {
            number: v["number"].as_u64()?,
            at: v["prompt"].as_u64()?,
        },
        "rewind" => Step::Rewind(v["number"].as_u64()),
        _ => return None,
    };
    Some(Turn {
        actor: v["actor"].as_str()?.to_owned(),
        step,
        line: None,
    })
}

/// Mark each line a rewind of its own actor took back.
pub(crate) fn apply(lines: &mut [Line], turns: &[Turn]) {
    let mut actors: BTreeMap<&str, (Vec<Step>, Vec<Option<usize>>)> = BTreeMap::new();
    for turn in turns {
        let (steps, places) = actors.entry(&turn.actor).or_default();
        steps.push(turn.step);
        places.push(turn.line);
    }
    for (steps, places) in actors.values() {
        if !steps.iter().any(|s| matches!(s, Step::Rewind(_))) {
            continue;
        }
        for (place, kept) in places.iter().zip(held(steps)) {
            if let Some(line) = place.and_then(|at| lines.get_mut(at)) {
                line.taken = !kept;
            }
        }
    }
}

/// A turn of `actor` opens with its `prompt`-th prompt. Written where a
/// ledger is kept; a mark that is not written only makes a later rewind
/// take back more.
pub fn mark(
    ws: &Workspace,
    (session, actor): (&str, &str),
    prompt: u64,
    cwd: &Path,
    (now, via): (i64, &str),
) -> Result<(), String> {
    let Some(path) = ledger::path(ws, session) else {
        return Ok(());
    };
    if !path.is_file() && !ledger::wanted(ws, cwd) {
        return Ok(());
    }
    let number = (ledger::read(&path).turns.iter())
        .filter_map(|turn| match turn.step {
            Step::Mark { number, .. } => Some(number),
            Step::Line | Step::Rewind(_) => None,
        })
        .max()
        .map_or(1, |last| last.saturating_add(1));
    let line = json!({"schema": SCHEMA, "at": crate::time::stamp(now), "session": session,
        "actor": actor, "event": "mark", "number": number, "prompt": prompt, "via": via});
    ledger::append(&path, &line)
}

/// `actor` goes back to before its `prompt`-th prompt. The number of the
/// mark it names, which is none when no mark is held for that prompt: then
/// all that was recorded is taken back. With no ledger there is nothing to
/// take.
pub fn rewind(
    ws: &Workspace,
    (session, actor): (&str, &str),
    prompt: u64,
    (now, via): (i64, &str),
) -> Result<Option<u64>, String> {
    let Some(path) = ledger::path(ws, session).filter(|p| p.is_file()) else {
        return Ok(None);
    };
    let steps: Vec<Step> = (ledger::read(&path).turns.iter())
        .filter(|turn| turn.actor == actor)
        .map(|turn| turn.step)
        .collect();
    let number = named(&steps, prompt);
    let line = json!({"schema": SCHEMA, "at": crate::time::stamp(now), "session": session,
        "actor": actor, "event": "rewind", "number": number, "via": via});
    ledger::append(&path, &line).map(|()| number)
}

#[cfg(test)]
mod tests {
    use super::super::ledger::{State, append, cut, read};
    use super::*;
    use std::io::Write as _;

    fn read_by(actor: &str, subject: &str) -> Value {
        json!({"schema": SCHEMA, "event": "post-tool", "actor": actor,
            "kind": "file.read", "subject": subject})
    }

    fn marked(number: u64, prompt: u64) -> Value {
        json!({"schema": SCHEMA, "event": "mark", "actor": "main",
            "number": number, "prompt": prompt})
    }

    fn back_to(number: Option<u64>) -> Value {
        json!({"schema": SCHEMA, "event": "rewind", "actor": "main", "number": number})
    }

    fn ledger_of(name: &str, lines: &[Value]) -> Result<ledger::Read, String> {
        let dir = writfold_runtime::testdir::Dir::new(name).map_err(|e| e.to_string())?;
        let path = dir.join("s.jsonl");
        for line in lines {
            append(&path, line)?;
        }
        Ok(read(&path))
    }

    fn taken(read: &ledger::Read) -> Vec<(&str, bool)> {
        (read.lines.iter())
            .filter(|l| !l.cut)
            .map(|l| (l.subject.as_str(), l.taken))
            .collect()
    }

    /// Another actor's read stays, and so does every cut: a rewind to a
    /// turn before one brings nothing back.
    #[test]
    fn a_rewind_takes_its_own_actors_lines_and_leaves_the_cuts() -> Result<(), String> {
        let got = ledger_of(
            "turns-actor",
            &[
                read_by("main", "a"),
                marked(1, 0),
                read_by("main", "b"),
                read_by("agent-1", "c"),
                cut("s", 0, "compact", "hook"),
                read_by("main", "d"),
                back_to(Some(1)),
                marked(2, 0),
                read_by("main", "e"),
            ],
        )?;
        assert_eq!(got.state, State::Whole);
        assert_eq!(
            taken(&got),
            [
                ("a", false),
                ("b", true),
                ("c", false),
                ("d", true),
                ("e", false)
            ]
        );
        assert_eq!(got.lines.iter().filter(|l| l.cut).count(), 1);
        Ok(())
    }

    #[test]
    fn a_rewind_with_no_mark_takes_all_that_came_before() -> Result<(), String> {
        for number in [None, Some(7)] {
            let got = ledger_of(
                "turns-unmarked",
                &[read_by("main", "a"), back_to(number), read_by("main", "b")],
            )?;
            assert_eq!(taken(&got), [("a", true), ("b", false)]);
        }
        Ok(())
    }

    /// What an older binary does with these lines: it reads on, and calls
    /// the ledger partial, which meets nothing the whole one would not.
    #[test]
    fn a_line_this_reader_does_not_know_is_read_past() -> Result<(), String> {
        let got = ledger_of(
            "turns-older",
            &[
                read_by("main", "a"),
                json!({"schema": SCHEMA, "event": "someday"}),
                read_by("main", "b"),
                cut("s", 0, "compact", "hook"),
            ],
        )?;
        assert!(matches!(got.state, State::Partial(_)), "{:?}", got.state);
        assert_eq!(got.lines.len(), 3);
        Ok(())
    }

    #[test]
    fn a_line_after_a_torn_one_is_not_joined_to_it() -> Result<(), String> {
        let dir = writfold_runtime::testdir::Dir::new("turns-torn").map_err(|e| e.to_string())?;
        let path = dir.join("s.jsonl");
        append(&path, &read_by("main", "a"))?;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(b"{\"schema\":").map_err(|e| e.to_string())?;
        append(&path, &back_to(None))?;
        assert_eq!(taken(&read(&path)), [("a", true)]);
        Ok(())
    }
}
