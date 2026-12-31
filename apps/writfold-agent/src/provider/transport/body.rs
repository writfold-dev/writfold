//! HTTP/1.1 response header parsing and async body streaming (plain and
//! chunked transfer-encoding) for [`super::wire`] (#1895).
use super::super::limits;
use super::wire::{Cancel, HeadErr, Wire, raced};
use super::{Got, Limits};
use std::io;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::time::Instant;

const MAX_HEAD_BYTES: usize = 64 * 1024;
const MAX_ERR_BODY: usize = 4096;

pub(super) struct ParsedHead {
    pub status: u16,
    pub retry_after: Option<u64>,
    pub chunked: bool,
    pub content_length: Option<u64>,
    pub kept: limits::Head,
}

pub(super) struct BodySink<'a> {
    pub got: &'a mut Got,
    pub tap: &'a mut dyn FnMut(&[u8]),
}

pub(super) async fn read_head(
    stream: &mut dyn Wire,
    cancel: &Cancel<'_>,
    deadline: Instant,
) -> Result<(ParsedHead, Vec<u8>), HeadErr> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0_u8; 4096];
    let split = loop {
        let n = raced(cancel, deadline, async {
            stream
                .read(&mut chunk)
                .await
                .map_err(|err| HeadErr::Other(format!("the request failed ({:?})", err.kind())))
        })
        .await?;
        if n == 0 {
            return Err(HeadErr::Other("the connection was lost".to_owned()));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > MAX_HEAD_BYTES {
            return Err(HeadErr::Other("response headers too large".to_owned()));
        }
    };
    let rest = buf[split + 4..].to_vec();
    let head = parse_head(&buf[..split])?;
    Ok((head, rest))
}

fn parse_head(bytes: &[u8]) -> Result<ParsedHead, HeadErr> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| HeadErr::Other("empty response".to_owned()))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| HeadErr::Other("malformed HTTP status line".to_owned()))?;
    let mut retry_after = None;
    let mut chunked = false;
    let mut content_length = None;
    let mut kept = Vec::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let lower = name.trim().to_ascii_lowercase();
        let val = value.trim();
        if lower == "retry-after" {
            retry_after = val.parse().ok();
        } else if lower == "transfer-encoding" {
            chunked = val.to_ascii_lowercase().contains("chunked");
        } else if lower == "content-length" {
            content_length = val.parse().ok();
        }
        if lower.starts_with(limits::KEPT) {
            kept.push((lower, val.to_owned()));
        }
    }
    Ok(ParsedHead {
        status,
        retry_after,
        chunked,
        content_length,
        kept,
    })
}

async fn read_body_chunk(
    stream: &mut dyn Wire,
    cancel: &Cancel<'_>,
    idle: Duration,
    total_at: Instant,
    buf: &mut [u8],
) -> Result<io::Result<usize>, String> {
    let deadline = total_at.min(Instant::now() + idle);
    match crate::runtime::race(
        cancel.wait(),
        tokio::time::timeout_at(deadline, stream.read(buf)),
    )
    .await
    {
        crate::runtime::Either::First(()) => Err("interrupted".to_owned()),
        crate::runtime::Either::Second(Ok(res)) => Ok(res),
        crate::runtime::Either::Second(Err(_)) => Err("the provider took too long".to_owned()),
    }
}

fn push_bytes(sink: &mut BodySink<'_>, bytes: &[u8], cap: usize) -> Result<(), String> {
    if bytes.is_empty() {
        return Ok(());
    }
    (sink.tap)(bytes);
    sink.got.body.extend_from_slice(bytes);
    if sink.got.body.len() > cap {
        return Err("the response is too large".to_owned());
    }
    Ok(())
}

pub(super) async fn read_plain(
    stream: &mut dyn Wire,
    rest: Vec<u8>,
    content_length: Option<u64>,
    (cancel, limits, total_at): (&Cancel<'_>, Limits, Instant),
    sink: &mut BodySink<'_>,
) -> Result<(), String> {
    let mut left = content_length;
    if !rest.is_empty() {
        let take = left.map_or(rest.len(), |rem| {
            usize::try_from(rem).unwrap_or(usize::MAX).min(rest.len())
        });
        push_bytes(sink, &rest[..take], limits.cap)?;
        if let Some(rem) = &mut left {
            *rem = rem.saturating_sub(take as u64);
        }
    }
    let mut buf = [0_u8; 8192];
    while left.is_none_or(|rem| rem > 0) {
        let want = left.map_or(buf.len(), |rem| {
            usize::try_from(rem).unwrap_or(usize::MAX).min(buf.len())
        });
        match read_body_chunk(stream, cancel, limits.idle, total_at, &mut buf[..want]).await? {
            Ok(0) => {
                if left.is_some_and(|rem| rem > 0) {
                    sink.got.cut = Some("the stream broke (UnexpectedEof)".to_owned());
                }
                return Ok(());
            }
            Ok(n) => {
                push_bytes(sink, &buf[..n], limits.cap)?;
                if let Some(rem) = &mut left {
                    *rem = rem.saturating_sub(n as u64);
                }
            }
            Err(err) => {
                sink.got.cut = Some(format!("the stream broke ({:?})", err.kind()));
                return Ok(());
            }
        }
    }
    Ok(())
}

async fn fill_until(
    stream: &mut dyn Wire,
    buf: &mut Vec<u8>,
    needle: &[u8],
    (cancel, limits, total_at): (&Cancel<'_>, Limits, Instant),
) -> Result<Result<usize, String>, String> {
    let mut scratch = [0_u8; 4096];
    loop {
        if let Some(pos) = buf.windows(needle.len()).position(|w| w == needle) {
            return Ok(Ok(pos));
        }
        if buf.len() > MAX_HEAD_BYTES {
            return Ok(Err("the stream broke (InvalidData)".to_owned()));
        }
        match read_body_chunk(stream, cancel, limits.idle, total_at, &mut scratch).await? {
            Ok(0) => return Ok(Err("the stream broke (UnexpectedEof)".to_owned())),
            Ok(n) => buf.extend_from_slice(&scratch[..n]),
            Err(err) => return Ok(Err(format!("the stream broke ({:?})", err.kind()))),
        }
    }
}

async fn read_chunk_payload(
    stream: &mut dyn Wire,
    buf: &mut Vec<u8>,
    mut need: usize,
    (cancel, limits, total_at): (&Cancel<'_>, Limits, Instant),
    sink: &mut BodySink<'_>,
) -> Result<bool, String> {
    let mut scratch = [0_u8; 8192];
    while need > 0 {
        if !buf.is_empty() {
            let take = need.min(buf.len());
            push_bytes(sink, &buf[..take], limits.cap)?;
            buf.drain(..take);
            need -= take;
            continue;
        }
        match read_body_chunk(stream, cancel, limits.idle, total_at, &mut scratch).await? {
            Ok(0) => {
                sink.got.cut = Some("the stream broke (UnexpectedEof)".to_owned());
                return Ok(false);
            }
            Ok(n) => buf.extend_from_slice(&scratch[..n]),
            Err(err) => {
                sink.got.cut = Some(format!("the stream broke ({:?})", err.kind()));
                return Ok(false);
            }
        }
    }
    while buf.len() < 2 {
        match read_body_chunk(stream, cancel, limits.idle, total_at, &mut scratch).await? {
            Ok(0) => {
                sink.got.cut = Some("the stream broke (UnexpectedEof)".to_owned());
                return Ok(false);
            }
            Ok(n) => buf.extend_from_slice(&scratch[..n]),
            Err(err) => {
                sink.got.cut = Some(format!("the stream broke ({:?})", err.kind()));
                return Ok(false);
            }
        }
    }
    buf.drain(..2);
    Ok(true)
}

pub(super) async fn read_chunked(
    stream: &mut dyn Wire,
    mut buf: Vec<u8>,
    (cancel, limits, total_at): (&Cancel<'_>, Limits, Instant),
    sink: &mut BodySink<'_>,
) -> Result<(), String> {
    loop {
        let pos = match fill_until(stream, &mut buf, b"\r\n", (cancel, limits, total_at)).await? {
            Ok(pos) => pos,
            Err(cut) => {
                sink.got.cut = Some(cut);
                return Ok(());
            }
        };
        let line = String::from_utf8_lossy(&buf[..pos]);
        let hex = line.split(';').next().unwrap_or("").trim();
        let Ok(need) = usize::from_str_radix(hex, 16) else {
            sink.got.cut = Some("the stream broke (InvalidData)".to_owned());
            return Ok(());
        };
        buf.drain(..pos + 2);
        if need == 0 {
            return Ok(());
        }
        if !read_chunk_payload(stream, &mut buf, need, (cancel, limits, total_at), sink).await? {
            return Ok(());
        }
    }
}

pub(super) async fn read_error_body(
    stream: &mut dyn Wire,
    rest: Vec<u8>,
    chunked: bool,
    cancel: &Cancel<'_>,
    deadline: Instant,
) -> String {
    let mut got = Got {
        body: Vec::new(),
        cut: None,
        head: Vec::new(),
    };
    let limits = Limits {
        idle: Duration::from_secs(5),
        total: Duration::from_secs(5),
        cap: MAX_ERR_BODY,
    };
    let mut noop = |_: &[u8]| {};
    let mut sink = BodySink {
        got: &mut got,
        tap: &mut noop,
    };
    let _ = if chunked {
        read_chunked(stream, rest, (cancel, limits, deadline), &mut sink).await
    } else {
        read_plain(
            stream,
            rest,
            Some(MAX_ERR_BODY as u64),
            (cancel, limits, deadline),
            &mut sink,
        )
        .await
    };
    let len = got.body.len().min(MAX_ERR_BODY);
    String::from_utf8_lossy(&got.body[..len]).into_owned()
}
