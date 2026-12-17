//! Write a bounded reply from one complete blob. No IO, path resolution or
//! authority check. Do not use this writer as the oracle for its own output.
use super::{Failure, Limit, MAX_SOURCE, MAX_TEXT, Request, request};
use crate::CodecError;
use serde::Serialize;

#[derive(Serialize)]
#[serde(untagged)]
enum Frame<'a> {
    Slice {
        text: &'a str,
        begin: usize,
        end: usize,
        size: usize,
        limit: Limit,
    },
    Error {
        error: Failure,
    },
}

fn encode(frame: &Frame<'_>) -> Result<Vec<u8>, CodecError> {
    serde_json::to_vec(frame).map_err(super::malformed)
}

/// Encode an observed tool failure, never a lost frame or a cancelled call.
pub fn encode_failure(error: Failure) -> Result<Vec<u8>, CodecError> {
    encode(&Frame::Error { error })
}

/// Render the requested whole lines of a complete source. The caller must
/// bind this blob to the exact path and subject independently. Never pass
/// a truncated prefix. LF ends a line; CR and all other characters are data.
pub fn project(arguments: &[u8], source: &[u8]) -> Result<Vec<u8>, CodecError> {
    let args = request(arguments)?;
    if !matches!(u32::try_from(source.len()), Ok(n) if n <= MAX_SOURCE) {
        return encode_failure(Failure::TooLarge);
    }
    let Ok(text) = std::str::from_utf8(source) else {
        return encode_failure(Failure::Binary);
    };
    if text.contains('\0') {
        return encode_failure(Failure::Binary);
    }
    let (begin, end, limit) = match offsets(&args, text) {
        Ok(range) => range,
        Err(failure) => return encode_failure(failure),
    };
    let slice = text
        .get(begin..end)
        .ok_or_else(|| CodecError::malformed("invalid read range"))?;
    encode(&Frame::Slice {
        text: slice,
        begin,
        end,
        size: text.len(),
        limit,
    })
}

fn offsets(args: &Request, text: &str) -> Result<(usize, usize, Limit), Failure> {
    let mut lines = text.split_inclusive('\n');
    let mut begin = 0_usize;
    for _ in 1..args.start {
        let line = lines.next().ok_or(Failure::OutOfRange)?;
        begin = begin.checked_add(line.len()).ok_or(Failure::TooLarge)?;
    }
    if begin == text.len() && begin != 0 {
        return Err(Failure::OutOfRange);
    }
    // Disjoint substrings of a single bounded source, including line endings.
    let mut end = begin;
    for (_, line) in (0..args.lines).zip(lines) {
        let next = end.checked_add(line.len()).ok_or(Failure::TooLarge)?;
        if next.checked_sub(begin).ok_or(Failure::TooLarge)? > MAX_TEXT {
            return if end == begin {
                Err(Failure::LineTooLong)
            } else {
                Ok((begin, end, Limit::Bytes))
            };
        }
        end = next;
    }
    let limit = if end == text.len() {
        Limit::Eof
    } else {
        Limit::Lines
    };
    Ok((begin, end, limit))
}
