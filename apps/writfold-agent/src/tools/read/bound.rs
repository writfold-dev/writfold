//! What one `read` returns of its bytes, and when it refuses (#534). An
//! unranged read returns at most [`DEFAULT_LINES`] lines and
//! [`DEFAULT_BYTES`] bytes, cut at a line; an explicit range may ask for up
//! to [`HARD_LINES`] and [`HARD_BYTES`] and is refused past them. A line
//! is never cut: one longer than the limit is refused with its length.
//! The bound only chooses the range; whether the reply is partial and what
//! is left is the proved `native::receipt::cover` over that range.
use writfold_core::extent::Lines;
use writfold_core::native::read::{Range, Stop};

pub const DEFAULT_LINES: u64 = 2000;
pub const DEFAULT_BYTES: usize = 256 * 1024;
pub const HARD_LINES: u64 = 10_000;
pub const HARD_BYTES: usize = 1024 * 1024;

/// `L5-L9`, `5-9` or `L5`: the first line and how many, 1-based.
pub fn range(args: &str) -> Option<(u64, u64)> {
    let args = args.trim();
    if args.is_empty() {
        return None;
    }
    let number = |text: &str| text.trim().trim_start_matches('L').parse::<u64>().ok();
    let (first, last) = match args.split_once('-') {
        Some((a, b)) => (number(a)?, number(b)?),
        None => (number(args)?, number(args)?),
    };
    (first >= 1 && last >= first).then(|| (first, last.saturating_sub(first).saturating_add(1)))
}

/// The range a `read`'s arguments name, and whether they ask for the bytes
/// as they are: `plain` alone or after the range.
pub fn form(args: &str) -> (&str, bool) {
    let args = args.trim();
    match args.strip_suffix("plain") {
        Some(range) if range.is_empty() || range.ends_with(' ') => (range.trim_end(), true),
        Some(_) | None => (args, false),
    }
}

/// `text`, whose first line is line `first` of what was read, with each
/// line's number before it: right-aligned to the last one's width, then
/// `│`. The gutter is the host's: it is put on after the kernel has judged
/// the reply against the bytes, and `edit` takes the text without it.
pub fn gutter(text: &str, first: u64) -> String {
    let count = u64::try_from(text.split_inclusive('\n').count()).unwrap_or(u64::MAX);
    let width = first
        .saturating_add(count.saturating_sub(1))
        .to_string()
        .len();
    (text.split_inclusive('\n').zip(first..))
        .map(|(line, number)| format!("{number:>width$}│{line}"))
        .collect()
}

/// Whether every line of `text` starts as a line of [`gutter`] does.
pub fn guttered(text: &str) -> bool {
    !text.is_empty()
        && text.lines().all(|line| {
            line.split_once('│').is_some_and(|(number, _)| {
                let digits = number.trim_start_matches(' ');
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            })
        })
}

/// The byte offset each line starts at.
pub fn starts(bytes: &[u8]) -> Vec<usize> {
    let mut out = vec![0];
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' && at.saturating_add(1) < bytes.len() {
            out.push(at.saturating_add(1));
        }
    }
    if bytes.is_empty() {
        out.clear();
    }
    out
}

/// Why a range cannot be read from a file of `total` lines, with the step
/// that would: a range that is not one, or one that starts after the end.
/// `cut` is said when only the file's first `total` lines were taken in:
/// the file need not end there, and another tool reaches the rest.
pub fn misfit(path: &str, args: &str, total: u64, cut: Option<&str>) -> Option<String> {
    if args.trim().is_empty() {
        return None;
    }
    let whole = if total == 0 {
        format!("read {path}")
    } else {
        format!("read {path} L1-L{total}")
    };
    match range(args) {
        None => Some(format!(
            "error: {:?} is not a line range (L5-L9, 5-9 or L5); next: {whole}",
            args.trim()
        )),
        Some((first, _)) if first > total => Some(match cut {
            Some(note) => format!(
                "error: line {first} of {path} is past the part a read takes in, which ends at line {total}\n{note}"
            ),
            None => format!(
                "error: {path} has {total} lines and the range starts at line {first}; next: {whole}"
            ),
        }),
        Some(_) => None,
    }
}

/// How the selection reads the lines: where it starts, how many lines it
/// may take and how many bytes.
struct Limits {
    first: u64,
    lines: u64,
    bytes: usize,
    /// The most bytes the reply's lines may be with their numbers, and what
    /// a number adds to a line.
    sent: usize,
    number: usize,
}

/// The selected lines of `bytes`: their byte range and their line counts,
/// or the refusal that names the next step. `name` is what a `next:` line
/// reads.
pub fn select(bytes: &[u8], name: &str, args: &str) -> Result<(Range, Lines), String> {
    selected(bytes, name, args, None)
}

/// [`select`] for a prompt's own read: the lines, numbered as they are sent,
/// are no more than `most` bytes, which is what is left of the prompt's total
/// (#1048).
pub fn within(bytes: &[u8], name: &str, args: &str, most: usize) -> Result<(Range, Lines), String> {
    selected(bytes, name, args, Some(most))
}

fn selected(
    bytes: &[u8],
    name: &str,
    args: &str,
    most: Option<usize>,
) -> Result<(Range, Lines), String> {
    let lines = starts(bytes);
    let total = u64::try_from(lines.len()).unwrap_or(u64::MAX);
    let explicit = range(args);
    let (first, asked, max_lines, max_bytes) = match explicit {
        Some((first, asked)) => (first, asked, HARD_LINES, HARD_BYTES),
        None => (1, DEFAULT_LINES, DEFAULT_LINES, DEFAULT_BYTES),
    };
    let available = total.saturating_sub(first.saturating_sub(1));
    let count = asked.min(available);
    if explicit.is_some() && count > max_lines {
        return Err(format!(
            "error: L{first}-L{} is {count} lines and a read returns at most {HARD_LINES}; next: read {name} L{first}-L{}",
            first.saturating_add(count).saturating_sub(1),
            first.saturating_add(HARD_LINES).saturating_sub(1)
        ));
    }
    let at = |line: u64| {
        let index = usize::try_from(line.saturating_sub(1)).unwrap_or(usize::MAX);
        lines.get(index).copied().unwrap_or(bytes.len())
    };
    let limits = Limits {
        first,
        lines: count.min(max_lines),
        bytes: max_bytes,
        sent: most.unwrap_or(usize::MAX),
        // As wide as the last number the reply can have (`gutter`).
        number: most.map_or(0, |_| {
            let last = first.saturating_add(count.min(max_lines));
            last.to_string().len().saturating_add('│'.len_utf8())
        }),
    };
    let (taken, cut) = fit(&at, &limits);
    let fits_a_read = at(first.saturating_add(1)).saturating_sub(at(first)) <= max_bytes;
    if taken == 0 && count > 0 && most.is_some() && fits_a_read {
        return Err(format!(
            "the 256 KiB of this prompt are used; next: read {name}"
        ));
    }
    if taken == 0 && count > 0 {
        return Err(too_long(
            name,
            first,
            at(first.saturating_add(1)) - at(first),
        ));
    }
    if cut && explicit.is_some() {
        return Err(format!(
            "error: L{first}-L{} is more than {HARD_BYTES} bytes and a read returns at most that; next: read {name} L{first}-L{}",
            first.saturating_add(count).saturating_sub(1),
            first.saturating_add(taken).saturating_sub(1)
        ));
    }
    let (begin, end) = (at(first), at(first.saturating_add(taken)));
    let stop = if end == bytes.len() {
        Stop::Eof
    } else if cut {
        Stop::Bytes
    } else {
        Stop::Lines
    };
    Ok((
        Range { begin, end, stop },
        Lines {
            first,
            returned: taken,
            total,
        },
    ))
}

/// How many whole lines fit the limits, and whether bytes cut the count.
fn fit(at: &dyn Fn(u64) -> usize, limits: &Limits) -> (u64, bool) {
    let begin = at(limits.first);
    let mut taken = 0;
    while taken < limits.lines {
        let end = at(limits.first.saturating_add(taken).saturating_add(1));
        let file = end.saturating_sub(begin);
        let numbers = usize::try_from(taken.saturating_add(1)).unwrap_or(usize::MAX);
        let sent = file.saturating_add(limits.number.saturating_mul(numbers));
        if file > limits.bytes || sent > limits.sent {
            return (taken, true);
        }
        taken = taken.saturating_add(1);
    }
    (taken, false)
}

/// A line that alone is more than a read returns is refused with its length.
fn too_long(name: &str, line: u64, length: usize) -> String {
    let next = if length <= HARD_BYTES {
        format!("read {name} L{line}")
    } else {
        format!("run sed -n '{line}p' {name} | head -c 4096")
    };
    format!(
        "error: line {line} of {name} is {length} bytes and a read returns whole lines of at most {} bytes; next: {next}",
        if length <= HARD_BYTES {
            DEFAULT_BYTES
        } else {
            HARD_BYTES
        }
    )
}

/// The step after a bounded read that stopped before the end: the next
/// window of lines, as a command the agent can run.
pub fn next(name: &str, lines: Lines) -> Option<String> {
    let after = lines.first.saturating_add(lines.returned);
    (after <= lines.total).then(|| {
        let last = after
            .saturating_add(DEFAULT_LINES)
            .saturating_sub(1)
            .min(lines.total);
        format!("next: read {name} L{after}-L{last}")
    })
}

/// The first `most` bytes of `file`, in whole lines when the part holds
/// one, and whether the file goes on after them.
pub(super) fn start_of<R: std::io::Read>(
    file: &mut R,
    most: u64,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut bytes = Vec::new();
    let mut part = std::io::Read::take(file, most.saturating_add(1));
    std::io::Read::read_to_end(&mut part, &mut bytes)?;
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let more = bytes.len() > most;
    if more {
        let end = (bytes.iter().take(most)).rposition(|byte| *byte == b'\n');
        bytes.truncate(end.map_or(most, |end| end.saturating_add(1)));
    }
    Ok((bytes, more))
}
