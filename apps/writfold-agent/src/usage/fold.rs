//! A month older than the previous one is rewritten once to one line for
//! each day and model, through a temporary file and a rename. No session
//! writes to such a month, so no line can arrive while it is rewritten; two
//! sessions that fold it at once write the same file.
use super::{HEADER, line::Line};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io, path::Path};
use writfold_runtime::fs::{Keep, replace};

/// The months of the record in `dir`, as `YYYY-MM`, the oldest first.
pub fn months(dir: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let month = name.to_str().and_then(|name| name.strip_suffix(".jsonl"));
        if let Some(month) = month.filter(|month| month.len() == 7) {
            found.push(month.to_owned());
        }
    }
    found.sort();
    Ok(found)
}

/// The month before `day`'s.
fn previous(day: &str) -> Option<String> {
    let year: u64 = day.get(..4)?.parse().ok()?;
    let month: u64 = day.get(5..7)?.parse().ok()?;
    let (year, month) = if month > 1 {
        (year, month - 1)
    } else {
        (year.checked_sub(1)?, 12)
    };
    Some(format!("{year:04}-{month:02}"))
}

fn plus(sum: &mut Option<u64>, more: Option<u64>) {
    if let Some(more) = more {
        *sum = Some(sum.unwrap_or(0).saturating_add(more));
    }
}

/// One line for each day, provider, sign-in mode and model: the sums, and
/// the last limits stated.
pub fn folded(lines: &[Line]) -> Vec<Line> {
    let mut kept: BTreeMap<[&str; 4], Line> = BTreeMap::new();
    for line in lines {
        let key = [&*line.day, &*line.provider, &*line.via, &*line.model];
        let Some(sum) = kept.get_mut(&key) else {
            let mut first = line.clone();
            first.folded = Some(line.requests());
            kept.insert(key, first);
            continue;
        };
        sum.folded = Some(sum.requests().saturating_add(line.requests()));
        sum.unreported = sum.unreported.saturating_add(line.unreported);
        plus(&mut sum.input, line.input);
        plus(&mut sum.cached, line.cached);
        plus(&mut sum.output, line.output);
        if line.stated.is_some() && (sum.stated.is_none() || line.at >= sum.at) {
            sum.stated.clone_from(&line.stated);
        }
        sum.at = sum.at.max(line.at);
    }
    kept.into_values().collect()
}

/// The lines of a file of the record, and how many were cut. Nothing for a
/// file another version wrote.
pub fn lines(text: &str) -> Option<(Vec<Line>, u64)> {
    let mut rows = text.lines();
    if rows.next() != Some(HEADER) {
        return None;
    }
    let (mut read, mut cut) = (Vec::new(), 0_u64);
    for row in rows.filter(|row| !row.is_empty()) {
        match Line::read(row) {
            Some(line) => read.push(line),
            // A count of cut lines that a fold kept.
            None => {
                let value: Option<Value> = serde_json::from_str(row).ok();
                let kept = value.and_then(|value| value.get("torn")?.as_u64());
                cut = cut.saturating_add(kept.unwrap_or(1));
            }
        }
    }
    Some((read, cut))
}

fn month(dir: &Path, name: &str) -> io::Result<()> {
    let path = dir.join(format!("{name}.jsonl"));
    let text = fs::read(&path)?;
    let Some((read, cut)) = lines(&String::from_utf8_lossy(&text)) else {
        return Ok(());
    };
    if read.iter().all(|line| line.folded.is_some()) {
        return Ok(());
    }
    let mut out = format!("{HEADER}\n");
    for line in folded(&read) {
        out.push_str(&line.written());
        out.push('\n');
    }
    if cut > 0 {
        out.push_str(&format!("{{\"torn\":{cut}}}\n"));
    }
    replace(&path, out.as_bytes(), Keep::Durable)
}

/// Fold every month before the one previous to `today`'s. A month that
/// cannot be folded stays as it was and is read as it is.
pub fn old(dir: &Path, today: &str) {
    let (Some(keep), Ok(found)) = (previous(today), months(dir)) else {
        return;
    };
    for name in found.iter().filter(|name| **name < keep) {
        // Folding only shortens the file: a month left as it was loses nothing.
        let _left_as_it_was = month(dir, name);
    }
}
