//! `repo.read/1` payload syntax (#146). No IO and no judgment about a
//! source's authenticity, attempt, permission or current contract binding.
mod project;
use crate::CodecError;
pub use project::{encode_failure, project};
use serde::{Deserialize, Serialize};

/// Closed dialect descriptor. Bind these exact bytes, not just the tool ID.
/// No schema evaluator, external references or customizable keywords.
pub const PROFILE: &[u8] = b"repo.read/1\n\
validator=read-json/1 adapter=git-path/1 effect=read:pinned-blob resources=none\n\
utf8-json-object unique-keys closed required-unless-default unsigned-decimal\n\
request<=8192 path=relative-git:1..4096(no-empty,dot,dotdot,.git,backslash,ascii-control) start=1..16777216:1 lines=1..2000:200\n\
response<=1048576 text=utf8-no-nul:0..131072 begin,end,size=0..16777216 limit=eof|lines|bytes\n\
or error=absent|unreadable|binary|too-large|out-of-range|line-too-long\n";

const MAX_SOURCE: u32 = 16_777_216;
const MAX_TEXT: usize = 131_072;

/// Decoded arguments, not a filesystem capability.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    /// Literal UTF-8 path within the host-selected snapshot.
    pub path: String,
    /// One-based line number, defaulting to the first line.
    pub start: u32,
    /// Maximum number of lines requested, defaulting to 200.
    pub lines: u32,
}

/// What the adapter reported, before any independent source comparison.
#[derive(Debug, PartialEq, Eq)]
pub enum Response {
    /// A claimed slice. Empty text does not mean absence.
    Text {
        /// Returned content with original line endings.
        text: String,
        /// Inclusive source byte offset.
        begin: u32,
        /// Exclusive source byte offset.
        end: u32,
        /// Byte length of the entire source.
        size: u32,
        /// Why the slice stopped.
        limit: Limit,
    },
    /// A tool failure, not a missing or broken transport frame.
    Error(Failure),
}

/// Reported stopping point, not proof of completeness.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Limit {
    /// Reached the end, possibly starting after an omitted prefix.
    Eof,
    /// Reached the requested number of lines.
    Lines,
    /// The next whole line would exceed the byte limit.
    Bytes,
}

/// Closed error vocabulary for a single read.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    /// The exact path was not in the named tree.
    Absent,
    /// Could not obtain verified file bytes.
    Unreadable,
    /// Not NUL-free UTF-8.
    Binary,
    /// The source exceeds the blob budget.
    TooLarge,
    /// The requested starting line does not exist.
    OutOfRange,
    /// Even the first requested line would exceed the result budget.
    LineTooLong,
}

// Deserialize directly, never via a map that already lost duplicate fields.
// Require a leading object: Serde also accepts positional arrays for structs.
fn object(bytes: &[u8], max: usize) -> Result<(), CodecError> {
    if bytes.len() > max {
        return Err(CodecError::malformed("read frame exceeds byte limit"));
    }
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(CodecError::malformed("expected read object"));
    }
    Ok(())
}

fn first() -> u32 {
    1
}

fn default_lines() -> u32 {
    200
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    path: String,
    #[serde(default = "first")]
    start: u32,
    #[serde(default = "default_lines")]
    lines: u32,
}

/// The caller retains the original bytes: defaults are for execution only.
pub fn request(bytes: &[u8]) -> Result<Request, CodecError> {
    object(bytes, 8192)?;
    let args: Arguments = serde_json::from_slice(bytes).map_err(malformed)?;
    if args.path.len() > 4096
        || args
            .path
            .bytes()
            .any(|b| b.is_ascii_control() || b == b'\\')
        || args
            .path
            .split('/')
            .any(|p| matches!(p, "" | "." | ".." | ".git"))
    {
        return Err(CodecError::malformed("expected a relative Git path"));
    }
    if !(1..=MAX_SOURCE).contains(&args.start) || !(1..=2000).contains(&args.lines) {
        return Err(CodecError::malformed(
            "read line number or count out of range",
        ));
    }
    Ok(Request {
        path: args.path,
        start: args.start,
        lines: args.lines,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slice {
    text: String,
    begin: u32,
    end: u32,
    size: u32,
    limit: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ErrorBody {
    error: String,
}

// Unknown keys/values may contain private data. Never echo decoder messages.
fn malformed(error: serde_json::Error) -> CodecError {
    CodecError::malformed(format!(
        "invalid read object at {}:{}",
        error.line(),
        error.column()
    ))
}

/// Parse one complete reply. Even a correctly parsed `Text` can be wrong.
pub fn response(bytes: &[u8]) -> Result<Response, CodecError> {
    object(bytes, 1_048_576)?;
    if let Ok(failure) = serde_json::from_slice::<ErrorBody>(bytes) {
        let kind = match failure.error.as_str() {
            "absent" => Failure::Absent,
            "unreadable" => Failure::Unreadable,
            "binary" => Failure::Binary,
            "too-large" => Failure::TooLarge,
            "out-of-range" => Failure::OutOfRange,
            "line-too-long" => Failure::LineTooLong,
            _ => return Err(CodecError::malformed("unknown read error")),
        };
        return Ok(Response::Error(kind));
    }
    let row: Slice = serde_json::from_slice(bytes).map_err(malformed)?;
    if row.text.len() > MAX_TEXT || row.text.contains('\0') {
        return Err(CodecError::malformed("invalid read text"));
    }
    if [row.begin, row.end, row.size]
        .iter()
        .any(|n| *n > MAX_SOURCE)
    {
        return Err(CodecError::malformed("read offset out of range"));
    }
    let limit = match row.limit.as_str() {
        "eof" => Limit::Eof,
        "lines" => Limit::Lines,
        "bytes" => Limit::Bytes,
        _ => return Err(CodecError::malformed("unknown read limit")),
    };
    Ok(Response::Text {
        text: row.text,
        begin: row.begin,
        end: row.end,
        size: row.size,
        limit,
    })
}
