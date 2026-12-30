//! Append-only `writfold-inbox/1` file format (#1082): single `O_APPEND`
//! writes under 4 KiB beginning with `\n`, and strict line parsing for
//! `native::absent::takes`.
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

/// Schema name registered in `laws/laws.toml` and `proofs/Calculus/Entity.lean`.
pub const SCHEMA: &str = "writfold-inbox/1";
/// Maximum byte length of a message body accepted by `send`.
pub const MAX_TEXT_BYTES: usize = 4_000;
/// Maximum byte length of one serialized inbox line (atomic `O_APPEND` bound).
pub const MAX_LINE_BYTES: usize = 4_096;

/// One parsed `writfold-inbox/1` record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Record {
    Opened {
        sitting: u64,
    },
    Closed {
        sitting: u64,
    },
    Mail {
        id: String,
        to: String,
        text: String,
    },
    Stop {
        id: String,
    },
}

/// One non-empty line read from the inbox file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawLine {
    /// 1-based non-empty line counter within the inbox file.
    pub number: usize,
    /// `Ok(record)` when the line fits (`fits = true`); `Err(why)` otherwise.
    pub parsed: Result<Record, String>,
}

/// Where the inbox file for `session` lives, beside `session-<id>.jsonl`.
pub fn path(git_dir: &Path, session: &str) -> PathBuf {
    git_dir
        .join("writfold")
        .join("journal")
        .join(format!("session-{session}.inbox.jsonl"))
}

/// Inbox path beside an already-resolved journal path `session-<id>.jsonl`.
pub fn beside_journal(journal_path: &Path) -> PathBuf {
    let stem = journal_path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".jsonl"))
        .unwrap_or("session");
    journal_path.with_file_name(format!("{stem}.inbox.jsonl"))
}

/// Encode `record` as one `\n{...}\n` payload under [`MAX_LINE_BYTES`].
pub fn encode_line(record: &Record) -> Result<Vec<u8>, String> {
    let value = match record {
        Record::Opened { sitting } => {
            json!({"schema": SCHEMA, "kind": "opened", "sitting": sitting})
        }
        Record::Closed { sitting } => {
            json!({"schema": SCHEMA, "kind": "closed", "sitting": sitting})
        }
        Record::Mail { id, to, text } => {
            if text.len() > MAX_TEXT_BYTES {
                return Err(format!(
                    "message is {} bytes (limit {MAX_TEXT_BYTES}); next: put it in a file in the work tree and name the path",
                    text.len()
                ));
            }
            json!({"schema": SCHEMA, "kind": "mail", "id": id, "to": to, "text": text})
        }
        Record::Stop { id } => json!({"schema": SCHEMA, "kind": "stop", "id": id}),
    };
    let json_text = value.to_string();
    let mut bytes = Vec::with_capacity(json_text.len() + 2);
    bytes.push(b'\n');
    bytes.extend_from_slice(json_text.as_bytes());
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE_BYTES {
        return Err(format!(
            "encoded inbox line is {} bytes (limit {MAX_LINE_BYTES}); next: put it in a file in the work tree and name the path",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// Append one record to `inbox_path` as a single `O_APPEND` write under 4 KiB
/// beginning with `\n`, and sync to disk.
pub fn append_record(inbox_path: &Path, record: &Record) -> Result<(), String> {
    let bytes = encode_line(record)?;
    if let Some(dir) = inbox_path.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(inbox_path)
        .map_err(|why| format!("{}: {why}", inbox_path.display()))?;
    // Single write call under 4 KiB so concurrent O_APPEND writers do not interleave.
    let wrote = file
        .write(&bytes)
        .map_err(|why| format!("{}: {why}", inbox_path.display()))?;
    if wrote < bytes.len() {
        file.write_all(&bytes[wrote..])
            .map_err(|why| format!("{}: {why}", inbox_path.display()))?;
    }
    file.sync_data()
        .map_err(|why| format!("{}: {why}", inbox_path.display()))
}

/// Parse one non-empty raw line (without its terminating `\n`).
pub fn parse_raw(raw: &[u8]) -> Result<Record, String> {
    if raw.len() > MAX_LINE_BYTES {
        return Err(format!(
            "line is {} bytes (over {MAX_LINE_BYTES}-byte bound)",
            raw.len()
        ));
    }
    let text = std::str::from_utf8(raw).map_err(|_| "line is not valid UTF-8".to_owned())?;
    let value: Value =
        serde_json::from_str(text).map_err(|why| format!("line does not parse: {why}"))?;
    let schema = value["schema"]
        .as_str()
        .ok_or_else(|| "missing schema".to_owned())?;
    if schema != SCHEMA {
        return Err(format!("unknown inbox schema {schema:?}"));
    }
    let kind = value["kind"]
        .as_str()
        .ok_or_else(|| "missing kind".to_owned())?;
    match kind {
        "opened" => Ok(Record::Opened {
            sitting: value["sitting"]
                .as_u64()
                .ok_or_else(|| "opened missing sitting".to_owned())?,
        }),
        "closed" => Ok(Record::Closed {
            sitting: value["sitting"]
                .as_u64()
                .ok_or_else(|| "closed missing sitting".to_owned())?,
        }),
        "mail" => parse_mail(&value),
        "stop" => {
            let id = non_empty(&value, "id")?;
            Ok(Record::Stop { id })
        }
        other => Err(format!("unknown inbox kind {other:?}")),
    }
}

fn parse_mail(value: &Value) -> Result<Record, String> {
    let id = non_empty(value, "id")?;
    let to = non_empty(value, "to")?;
    let text = value["text"]
        .as_str()
        .ok_or_else(|| "mail missing text".to_owned())?
        .to_owned();
    if text.len() > MAX_TEXT_BYTES {
        return Err(format!(
            "mail text is {} bytes (over {MAX_TEXT_BYTES}-byte bound)",
            text.len()
        ));
    }
    Ok(Record::Mail { id, to, text })
}

fn non_empty(value: &Value, key: &str) -> Result<String, String> {
    let text = value[key]
        .as_str()
        .ok_or_else(|| format!("missing {key}"))?;
    if text.is_empty() {
        return Err(format!("empty {key}"));
    }
    Ok(text.to_owned())
}

/// Read complete newline-terminated non-empty lines starting at `*offset`.
/// Advances `*offset` past the last complete `\n` and increments `*line_no`
/// for every non-empty line.
pub fn read_from(
    inbox_path: &Path,
    offset: &mut u64,
    line_no: &mut usize,
) -> io::Result<Vec<RawLine>> {
    let mut file = match File::open(inbox_path) {
        Ok(file) => file,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    let len = file.metadata()?.len();
    if len <= *offset {
        return Ok(Vec::new());
    }
    file.seek(SeekFrom::Start(*offset))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    let whole = buf
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last.saturating_add(1));
    if whole == 0 {
        return Ok(Vec::new());
    }
    *offset = offset.saturating_add(u64::try_from(whole).unwrap_or(u64::MAX));
    let mut out = Vec::new();
    for raw in buf[..whole].split(|byte| *byte == b'\n') {
        if raw.is_empty() {
            continue;
        }
        *line_no = line_no.saturating_add(1);
        out.push(RawLine {
            number: *line_no,
            parsed: parse_raw(raw),
        });
    }
    Ok(out)
}

/// Scan all complete records from byte 0 up to EOF, returning each record
/// together with its byte end offset and 1-based line number.
pub fn scan_all(inbox_path: &Path) -> io::Result<Vec<(u64, RawLine)>> {
    let mut file = match File::open(inbox_path) {
        Ok(file) => file,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    let whole = buf
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last.saturating_add(1));
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut line_no = 0usize;
    for chunk in buf[..whole].split_inclusive(|byte| *byte == b'\n') {
        pos = pos.saturating_add(chunk.len());
        let raw = chunk.strip_suffix(b"\n").unwrap_or(chunk);
        if raw.is_empty() {
            continue;
        }
        line_no = line_no.saturating_add(1);
        out.push((
            u64::try_from(pos).unwrap_or(u64::MAX),
            RawLine {
                number: line_no,
                parsed: parse_raw(raw),
            },
        ));
    }
    Ok(out)
}
