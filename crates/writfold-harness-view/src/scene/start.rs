//! The session-start block, as the operator sees it (display only, #984).
//!
//! Core's start packet is what the model is given; it is kept whole in the
//! journal and the model's context. The scrollback shows a short summary
//! (the run, its last note capped to 3 rows, whether a policy is set) and one
//! receipt line computed from the packet's `# coverage=…` trailer. Ctrl+O
//! shows the full note and the machine rows (`# note:`, `# coverage=`).
use crate::cells::Room;
use crate::cells::{Look, rows};
use crate::{
    line::{Line, Tone},
    scene::Block,
};

/// The source name Core's session-start packet is injected under.
pub const SOURCE: &str = "session-start";

/// Maximum rows of `last note:` shown in the transcript before folding (#984).
pub const NOTE_MAX_ROWS: usize = 3;

/// One-row guidance shown on a fresh run whose only checkpoint is the opening one (#984).
pub const FIRST_START_ROW: &str = "a new run: say what you want done; it is recorded as you go";

/// The summary rows and the machine rows of a start packet, or `None`
/// when `text` carries no coverage trailer (shown as it is then).
pub fn split(text: &str) -> Option<(String, String)> {
    split_with(text, None, None)
}

/// Like [`split`], also annotating the last note with its age and whether
/// `HEAD` moved since the checkpoint was written (#984).
pub fn split_with(
    text: &str,
    now_unix: Option<i64>,
    current_head: Option<&str>,
) -> Option<(String, String)> {
    let machine: Vec<&str> = text.lines().filter(|l| l.starts_with("# ")).collect();
    if !machine.iter().any(|l| l.starts_with("# coverage=")) {
        return None;
    }
    let plain: Vec<&str> = text.lines().filter(|l| !l.starts_with("# ")).collect();
    let mut rows_out = Vec::new();
    let note = last_note(&plain);
    let title = run_title(&plain);
    if is_first_start(&plain, title.as_deref(), note.as_deref()) {
        rows_out.push(FIRST_START_ROW.to_owned());
    } else {
        if let Some(run) = title {
            rows_out.push(format!("run: {run}"));
        }
        if let Some(note) = note {
            let meta = note_meta(&plain, now_unix, current_head);
            let label = match meta {
                Some(meta) => format!("last note ({meta}): {note}"),
                None => format!("last note: {note}"),
            };
            rows_out.push(label);
        }
    }
    if machine
        .iter()
        .any(|l| l.contains("policy: none configured"))
    {
        rows_out.push("no policy configured".to_owned());
    }
    Some((rows_out.join("\n"), machine.join("\n")))
}

/// Whether this packet represents a brand-new harness run with only its opening checkpoint (#984).
fn is_first_start(plain: &[&str], title: Option<&str>, note: Option<&str>) -> bool {
    let opening_note = note.is_some_and(|n| n.trim() == "started by writfold-agent");
    if !opening_note {
        return false;
    }
    let entry_one_of_one = plain
        .iter()
        .any(|l| l.starts_with("checkpoint ") && l.contains("entry 1 of 1"));
    let default_title = title == Some("Harness session");
    entry_one_of_one || default_title
}

/// The head, the rows and the machine row of the instructions block
/// (#846), from what the engine said.
pub fn instructions(text: &str) -> Option<(String, String, String)> {
    let (rows_text, trailer) = match text.rsplit_once('\n') {
        Some((rows_text, trailer)) => (rows_text, trailer),
        None => ("", text),
    };
    let files = field(trailer, "files").filter(|_| trailer.starts_with("# coverage="))?;
    let head = match files {
        "0" => "Instructions(none)".to_owned(),
        "1" => format!("Instructions(1 file){WHOSE}"),
        many => format!("Instructions({many} files){WHOSE}"),
    };
    Some((head, rows_text.to_owned(), trailer.to_owned()))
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

/// Slice of `plain` starting after the `Current run` header if present.
fn current_run_section<'a>(plain: &'a [&'a str]) -> &'a [&'a str] {
    match plain.iter().position(|l| l.starts_with("Current run")) {
        Some(at) => plain.get(at.saturating_add(1)..).unwrap_or(plain),
        None => plain,
    }
}

/// The current run's title: `run <id> [open] <title>`, from the packet's
/// current-run section when it has one.
fn run_title(plain: &[&str]) -> Option<String> {
    let rows_slice = current_run_section(plain);
    let row = rows_slice.iter().find(|l| l.starts_with("run "))?;
    let (_, rest) = bare(row).split_once("] ")?;
    let title = rest.split(" (checkpoint").next().unwrap_or(rest).trim();
    (!title.is_empty()).then(|| title.to_owned())
}

/// Full text of the latest checkpoint's `note:` line(s).
fn last_note(plain: &[&str]) -> Option<String> {
    let section = current_run_section(plain);
    if let Some(cp_idx) = section.iter().rposition(|l| l.starts_with("checkpoint ")) {
        let mut parts = Vec::new();
        for line in section.get(cp_idx.saturating_add(1)..).unwrap_or(&[]) {
            if let Some(text) = line.trim().strip_prefix("note: ") {
                let clean = bare(text);
                if !clean.is_empty() {
                    parts.push(clean);
                }
            } else if !line.starts_with(' ') {
                break;
            }
        }
        if !parts.is_empty() {
            return Some(parts.join(" "));
        }
    }
    let row = plain
        .iter()
        .rev()
        .find_map(|l| l.trim().strip_prefix("note: "))?;
    Some(bare(row).to_owned())
}

/// Optional age (`2 h ago`) and `HEAD has moved since` annotation for the last note (#984).
fn note_meta(plain: &[&str], now_unix: Option<i64>, current_head: Option<&str>) -> Option<String> {
    let section = current_run_section(plain);
    let cp_line = section
        .iter()
        .rev()
        .find(|l| l.starts_with("checkpoint "))
        .copied();
    let age = cp_line
        .and_then(|l| l.strip_prefix("checkpoint "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(parse_rfc3339_utc)
        .and_then(|ts| now_unix.map(|now| format_age(now.saturating_sub(ts))));
    let moved = current_head
        .filter(|h| !h.is_empty())
        .and_then(|cur| checkpoint_commit(section).map(|recorded| !commits_match(&recorded, cur)))
        .unwrap_or(false);
    match (age, moved) {
        (Some(age), true) => Some(format!("{age} · HEAD has moved since")),
        (Some(age), false) => Some(age),
        (None, true) => Some("HEAD has moved since".to_owned()),
        (None, false) => None,
    }
}

/// Extract a recorded commit SHA from the current-run / checkpoint lines if present.
fn checkpoint_commit(section: &[&str]) -> Option<String> {
    for line in section.iter().rev() {
        let trimmed = bare(line);
        for prefix in [
            "field: head=",
            "field: commit=",
            "field: base_commit=",
            "head=",
            "commit=",
        ] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let sha = rest.split_whitespace().next().unwrap_or("");
                if sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(sha.to_owned());
                }
            }
        }
    }
    None
}

fn commits_match(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || (a.len() >= 7
            && b.len() >= 7
            && (a.to_ascii_lowercase().starts_with(&b.to_ascii_lowercase())
                || b.to_ascii_lowercase().starts_with(&a.to_ascii_lowercase())))
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` to Unix seconds (pure integer Gregorian math).
fn parse_rfc3339_utc(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' || !s.ends_with('Z') {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

/// Howard Hinnant's civil-to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn format_age(delta_secs: i64) -> String {
    let secs = delta_secs.max(0);
    if secs < 60 {
        "just now".to_owned()
    } else if secs < 3_600 {
        format!("{} m ago", secs / 60)
    } else if secs < 48 * 3_600 {
        format!("{} h ago", secs / 3_600)
    } else {
        format!("{} d ago", secs / 86_400)
    }
}

/// A field `key=value` of the trailer.
fn field<'a>(trailer: &'a str, key: &str) -> Option<&'a str> {
    trailer
        .split_whitespace()
        .find_map(|word| word.strip_prefix(key)?.strip_prefix('='))
}

/// Why a start packet was partial, when a `# note:` line names it (#984).
fn partial_reason(trailer: &str) -> Option<&'static str> {
    for line in trailer.lines() {
        if line.contains("no project matched")
            || line.contains("no asset's locator is this repository")
            || line.contains("no asset names this repository")
        {
            return Some("no asset names this repository");
        }
    }
    None
}

/// The one receipt line of a start block: `complete` when nothing was left out,
/// or what was left out in place of bare `partial` (#984).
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
    let worst = rank(&line);
    let reason = (worst == 1).then(|| partial_reason(trailer)).flatten();
    let (tone, lead) = match (worst, reason) {
        (0, _) => (Tone::Good, Some("complete")),
        (1, Some(_)) => (Tone::Amber, None),
        (1, None) => (Tone::Amber, Some("partial")),
        _ => (Tone::Dim, Some("unknown")),
    };
    let mut words = Vec::new();
    if let Some(word) = lead {
        words.push(word.to_owned());
    }
    if let Some(records) = field(line, "records") {
        words.push(format!("{records} records"));
    }
    if let Some(reason) = reason {
        words.push(reason.to_owned());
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
