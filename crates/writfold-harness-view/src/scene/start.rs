//! The session-start block, as the operator sees it (display only).
//!
//! Core's start packet is what the model is given; it is kept whole in the
//! journal and the model's context. The scrollback shows a short summary
//! (the run, its last note, whether a policy is set) and one receipt line
//! computed from the packet's `# coverage=…` trailer. Ctrl+O shows the
//! machine rows (`# note:`, `# coverage=`) as they are.
use crate::cells::Room;
use crate::cells::{Look, rows};
use crate::{
    line::{Line, Tone},
    scene::Block,
};

/// The source name Core's session-start packet is injected under.
pub const SOURCE: &str = "session-start";

/// The summary rows and the machine rows of a start packet, or `None`
/// when `text` carries no coverage trailer (shown as it is then).
pub fn split(text: &str) -> Option<(String, String)> {
    let machine: Vec<&str> = text.lines().filter(|l| l.starts_with("# ")).collect();
    if !machine.iter().any(|l| l.starts_with("# coverage=")) {
        return None;
    }
    let plain: Vec<&str> = text.lines().filter(|l| !l.starts_with("# ")).collect();
    let mut rows = Vec::new();
    if let Some(run) = run_title(&plain) {
        rows.push(format!("run: {run}"));
    }
    if let Some(note) = last_note(&plain) {
        rows.push(format!("last note: {note}"));
    }
    if machine
        .iter()
        .any(|l| l.contains("policy: none configured"))
    {
        rows.push("no policy configured".to_owned());
    }
    Some((rows.join("\n"), machine.join("\n")))
}

/// The head, the rows and the machine row of the instructions block
/// (#846), from what the engine said.
pub fn instructions(text: &str) -> Option<(String, String, String)> {
    let (rows, trailer) = match text.rsplit_once('\n') {
        Some((rows, trailer)) => (rows, trailer),
        None => ("", text),
    };
    let files = field(trailer, "files").filter(|_| trailer.starts_with("# coverage="))?;
    let head = match files {
        "0" => "Instructions(none)".to_owned(),
        "1" => format!("Instructions(1 file){WHOSE}"),
        many => format!("Instructions({many} files){WHOSE}"),
    };
    Some((head, rows.to_owned(), trailer.to_owned()))
}

const WHOSE: &str = " · your notes and the project's, given to the model as conventions";

/// Whether a block is the instructions block: all its rows are shown,
/// since each names a file that was or was not given to the model.
pub fn is_instructions(block: &Block) -> bool {
    block.head.starts_with("Instructions(")
}

/// Drop a row's source (` @path:line`) and flags (` !current`).
fn bare(row: &str) -> &str {
    let row = row.split(" @").next().unwrap_or(row);
    row.split(" !").next().unwrap_or(row).trim()
}

/// The current run's title: `run <id> [open] <title>`, from the packet's
/// current-run section when it has one.
fn run_title(plain: &[&str]) -> Option<String> {
    let from = plain.iter().position(|l| l.starts_with("Current run"));
    let rows = plain.get(from.map_or(0, |at| at.saturating_add(1))..)?;
    let row = rows.iter().find(|l| l.starts_with("run "))?;
    let (_, rest) = bare(row).split_once("] ")?;
    let title = rest.split(" (checkpoint").next().unwrap_or(rest).trim();
    (!title.is_empty()).then(|| title.to_owned())
}

fn last_note(plain: &[&str]) -> Option<String> {
    let row = plain
        .iter()
        .rev()
        .find_map(|l| l.trim().strip_prefix("note: "))?;
    Some(bare(row).to_owned())
}

/// A field `key=value` of the trailer.
fn field<'a>(trailer: &'a str, key: &str) -> Option<&'a str> {
    trailer
        .split_whitespace()
        .find_map(|word| word.strip_prefix(key)?.strip_prefix('='))
}

/// The one receipt line of a start block: coverage first, then the
/// records it covers, in the tone of the coverage.
pub fn receipt(trailer: &str) -> Option<(Tone, String)> {
    // A packet of several parts is only as covered as its worst part.
    let rank = |line: &&str| match field(line, "coverage") {
        Some("complete") => 0,
        Some("partial") => 1,
        _ => 2,
    };
    let line = trailer
        .lines()
        .filter(|l| l.starts_with("# coverage="))
        .max_by_key(rank)?;
    let (word, tone) = match rank(&line) {
        0 => ("complete", Tone::Good),
        1 => ("partial", Tone::Amber),
        _ => ("unknown", Tone::Dim),
    };
    let mut words = vec![word.to_owned()];
    if let Some(records) = field(line, "records") {
        words.push(format!("{records} records"));
    }
    if let Some(files) = field(line, "files") {
        let plural = if files == "1" { "" } else { "s" };
        words.push(format!("{files} file{plural}"));
    }
    let bytes = field(line, "bytes").and_then(|bytes| bytes.parse().ok());
    if let Some(bytes) = bytes.filter(|bytes| *bytes > 0) {
        words.push(writfold_harness::instructions::size(bytes));
    }
    Some((tone, words.join(" · ")))
}

/// The receipt line, then (with `trailer`) the machine rows as they are.
pub fn closing(block: &Block, room: Room, trailer: bool, out: &mut Vec<Line>) {
    let Some((tone, words)) = receipt(&block.tail) else {
        return;
    };
    rows(
        out,
        Look::new("  ⎿ ", "    ", Tone::Faint, tone),
        &words,
        room,
    );
    if trailer {
        for row in block.tail.lines() {
            crate::result::raw(out, row, room);
        }
    }
}

#[cfg(test)]
mod tests;
