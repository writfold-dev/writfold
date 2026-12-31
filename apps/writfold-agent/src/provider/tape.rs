//! A recording of the provider's exchanges (#470): `--record FILE` writes
//! each request and response as one JSON line with secrets taken out, and
//! `--replay-provider FILE` serves them back with no network and no key,
//! so one keyed session becomes a fixture.
//!
//! Redaction runs on the way in and again on the way to the file: the API
//! key, anything shaped like one, a bearer token, and every value of the
//! environment that is long enough to be a secret rather than a word. No
//! header is written but those that state limits, so `Authorization` is
//! never in a recording.
//! A response is kept as text (lossy for bytes that are not UTF-8).
use super::limits::Head;
use super::transport::{Endpoint, Got, Lost, Secret};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// Environment values shorter than this are words, not secrets.
const SECRET_MIN: usize = 6;

/// Where exchanges go, or come from.
#[derive(Clone)]
pub enum Tape {
    Off,
    Record(Arc<Mutex<std::fs::File>>),
    Replay(
        Arc<Mutex<Vec<Exchange>>>,
        bool,
        Option<crate::pictures::Pictures>,
    ),
}

pub struct Exchange {
    request: String,
    response: String,
    cut: Option<String>,
    head: Head,
    error: Option<String>,
    used: bool,
}

impl Tape {
    /// A new file, private to this user; an existing recording is not
    /// overwritten.
    pub fn record(path: &Path) -> Result<Self, String> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|why| format!("cannot create the recording {}: {why}", path.display()))?;
        Ok(Tape::Record(Arc::new(Mutex::new(file))))
    }

    pub fn replay(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|why| format!("cannot read the recording {}: {why}", path.display()))?;
        let mut all = Vec::new();
        for (at, line) in text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
        {
            let value: Value = serde_json::from_str(line)
                .map_err(|why| format!("the recording's line {} is not JSON: {why}", at + 1))?;
            let text = |key: &str| value[key].as_str().map(str::to_owned);
            let (Some(request), Some(response)) = (text("request"), text("response")) else {
                return Err(format!("the recording's line {} has no exchange", at + 1));
            };
            all.push(Exchange {
                request,
                response,
                cut: text("cut"),
                head: (value["head"].as_object().into_iter().flatten())
                    .filter_map(|(name, said)| Some((name.clone(), said.as_str()?.to_owned())))
                    .collect(),
                error: text("error"),
                used: false,
            });
        }
        Ok(Tape::Replay(Arc::new(Mutex::new(all)), false, None))
    }

    /// Attach the session picture store for replay digest verification (#1577).
    pub fn with_pictures(self, pictures: crate::pictures::Pictures) -> Self {
        match self {
            Tape::Replay(all, lenient, _) => Tape::Replay(all, lenient, Some(pictures)),
            other => other,
        }
    }

    /// Order only: a request that differs from the recording is served the
    /// next exchange not yet served, and the difference is printed.
    pub fn lenient(self) -> Self {
        match self {
            Tape::Replay(all, _, pics) => Tape::Replay(all, true, pics),
            other => other,
        }
    }

    /// Whether the recorded session used a ChatGPT plan, whose requests are
    /// built differently; `None` when nothing is replayed. A replay reads
    /// no sign-in, so the recording has to say.
    pub fn planned(&self) -> Option<bool> {
        let Tape::Replay(all, ..) = self else {
            return None;
        };
        let all = all.lock().ok()?;
        let first: Value = serde_json::from_str(&all.first()?.request).ok()?;
        Some(super::plan::is_grouped(&first))
    }

    pub fn replaying(&self) -> bool {
        matches!(self, Tape::Replay(..))
    }

    /// One exchange: live (and recorded), or from the recording. A request
    /// is matched by its redacted bytes; failing that, the next one not yet
    /// served, so a replay under another environment still runs in order.
    #[cfg(test)]
    pub fn post(
        &self,
        endpoint: &Endpoint,
        body: &str,
        cancel: &Arc<AtomicBool>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        self.post_notified(endpoint, body, cancel, None, tap)
    }

    /// As [`Tape::post`], with an optional async cancel notifier so live
    /// provider requests cancel immediately without polling (#1895).
    pub fn post_notified(
        &self,
        endpoint: &Endpoint,
        body: &str,
        cancel: &Arc<AtomicBool>,
        wake: Option<&tokio::sync::Notify>,
        tap: &mut dyn FnMut(&[u8]),
    ) -> Result<Got, Lost> {
        match self {
            Tape::Off => endpoint.post_tapped_notified(body, cancel, wake, tap),
            Tape::Record(file) => {
                let got = endpoint.post_tapped_notified(body, cancel, wake, tap);
                self.write(file, endpoint.key.secret(), body, &got);
                got
            }
            Tape::Replay(all, lenient, pics) => {
                let sent = scrub_pictures(&redact(body, None));
                let mut all = all
                    .lock()
                    .map_err(|why| format!("the recording is unavailable: {why}"))?;
                let at = select_replay_entry(&all, &sent, *lenient, pics.as_ref())?;
                let one = &mut all[at];
                verify_replay_pictures(&one.request, pics.as_ref())?;
                one.used = true;
                match &one.error {
                    Some(why) => Err(Lost {
                        why: why.clone(),
                        head: one.head.clone(),
                        fault: writfold_core::native::picture::Fault::Other,
                        status: None,
                    }),
                    None => Ok(Got {
                        body: one.response.clone().into_bytes(),
                        cut: one.cut.clone(),
                        head: one.head.clone(),
                    }),
                }
            }
        }
    }

    fn write(
        &self,
        file: &Mutex<std::fs::File>,
        key: &Secret,
        body: &str,
        got: &Result<Got, Lost>,
    ) {
        let clean = |text: &str| redact(text, Some(key));
        let clean_req = |text: &str| scrub_pictures(&redact(text, Some(key)));
        let line = match got {
            Ok(got) => json!({"request": clean_req(body),
                "response": clean(&String::from_utf8_lossy(&got.body)),
                "cut": got.cut.as_deref().map(clean),
                "head": named(&got.head, clean)}),
            Err(lost) => json!({"request": clean_req(body), "response": "",
                "error": clean(&lost.why), "head": named(&lost.head, clean)}),
        };
        if let Ok(mut file) = file.lock() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed or broken output cannot be told about, and the caller goes on"
            )]
            let _ = writeln!(file, "{line}").and_then(|()| file.sync_data());
        }
    }
}

fn named(head: &Head, clean: impl Fn(&str) -> String) -> Value {
    Value::Object(
        (head.iter())
            .map(|(name, said)| (name.clone(), clean(said).into()))
            .collect(),
    )
}

/// Where two request bodies first differ, as a path into the JSON
/// (`input[2].content`), or that they are not both JSON.
pub fn first_difference(recorded: &str, sent: &str) -> String {
    let (Ok(a), Ok(b)) = (
        serde_json::from_str::<Value>(recorded),
        serde_json::from_str::<Value>(sent),
    ) else {
        return "the body is not JSON".to_owned();
    };
    let mut path = String::new();
    if differ(&a, &b, &mut path) {
        format!("field `{}` differs", path.trim_start_matches('.'))
    } else {
        "the bytes differ, not the fields".to_owned()
    }
}

fn differ(a: &Value, b: &Value, path: &mut String) -> bool {
    let keep = path.len();
    let found = match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: Vec<&String> = x
                .keys()
                .chain(y.keys().filter(|k| !x.contains_key(*k)))
                .collect();
            keys.into_iter().any(|key| {
                path.push('.');
                path.push_str(key);
                match (x.get(key), y.get(key)) {
                    (Some(p), Some(q)) => differ(p, q, path),
                    _ => true,
                }
            })
        }
        (Value::Array(x), Value::Array(y)) => (0..x.len().max(y.len())).any(|at| {
            path.push_str(&format!("[{at}]"));
            match (x.get(at), y.get(at)) {
                (Some(p), Some(q)) => differ(p, q, path),
                _ => true,
            }
        }),
        _ => a != b,
    };
    if !found {
        path.truncate(keep);
    }
    found
}

/// `text` with the key, key-shaped words, a bearer token, the long values
/// of the environment and the provider's opaque reasoning taken out.
pub fn redact(text: &str, key: Option<&Secret>) -> String {
    let mut text = key.map_or_else(|| text.to_owned(), |key| key.hide(text));
    let mut values: Vec<String> = std::env::vars()
        .map(|(_, value)| value)
        .filter(|value| value.len() >= SECRET_MIN)
        .collect();
    values.sort_by_key(|value| std::cmp::Reverse(value.len()));
    values.dedup();
    for value in values {
        text = text.replace(&value, "[env]");
    }
    let text = token_after(&text, "\"encrypted_content\":\"", false, |c| c != '"');
    let text = token_after(&text, "sk-", true, |c| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_'
    });
    token_after(&text, "Bearer ", false, |c| {
        c.is_ascii_alphanumeric() || "-_.~+/=".contains(c)
    })
}

/// Each `marker` and the token of `ok` characters after it becomes `[key]`
/// (the marker is part of the token when `inside`). The same on the live
/// side and the recorded one, whatever the key was.
fn token_after(text: &str, marker: &str, inside: bool, ok: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        if !inside {
            out.push_str(marker);
        }
        let token = &after[marker.len()..];
        let len = token.find(|c: char| !ok(c)).unwrap_or(token.len());
        out.push_str("[key]");
        rest = &token[len..];
    }
    out.push_str(rest);
    out
}

const PNG_DATA_PREFIX: &str = "data:image/png;base64,";
const PNG_DIGEST_PREFIX: &str = "data:image/png;sha256:";

/// Replace inline base64 PNG data URIs in a request body with digest
/// placeholders (`data:image/png;sha256:<hex>`), so a tape never holds
/// picture bytes (#1577).
pub fn scrub_pictures(body: &str) -> String {
    if !body.contains(PNG_DATA_PREFIX) {
        return body.to_owned();
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find(PNG_DATA_PREFIX) {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let payload = &after[PNG_DATA_PREFIX.len()..];
        let end = payload.find('"').unwrap_or(payload.len());
        let b64 = &payload[..end];
        let digest = crate::auth::b64::decode_standard(b64)
            .map(|bytes| crate::pictures::sha256_hex(&bytes))
            .unwrap_or_else(|| crate::pictures::sha256_hex(b64.as_bytes()));
        out.push_str(PNG_DIGEST_PREFIX);
        out.push_str(&digest);
        rest = &payload[end..];
    }
    out.push_str(rest);
    out
}

/// All `data:image/png;sha256:<hex>` digests referenced in a recorded request.
pub fn referenced_digests(recorded: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = recorded;
    while let Some(at) = rest.find(PNG_DIGEST_PREFIX) {
        let after = &rest[at + PNG_DIGEST_PREFIX.len()..];
        let end = after.find('"').unwrap_or(after.len());
        let hex = &after[..end];
        if crate::pictures::is_valid_digest(hex) {
            out.push(hex.to_owned());
        }
        rest = &after[end..];
    }
    out
}

fn verify_replay_pictures(
    recorded: &str,
    pics: Option<&crate::pictures::Pictures>,
) -> Result<(), Lost> {
    let Some(store) = pics else {
        return Ok(());
    };
    for digest in referenced_digests(recorded) {
        if store.read_verified(&digest).is_none() {
            return Err(format!(
                "replay: picture sha256:{digest} is missing from the session store"
            )
            .into());
        }
    }
    Ok(())
}

fn select_replay_entry(
    all: &[Exchange],
    sent: &str,
    lenient: bool,
    pics: Option<&crate::pictures::Pictures>,
) -> Result<usize, Lost> {
    if let Some(at) = all.iter().position(|e| !e.used && e.request == sent) {
        return Ok(at);
    }
    let first = all
        .iter()
        .position(|e| !e.used)
        .ok_or_else(|| "the recording has no exchange left".to_owned())?;
    verify_replay_pictures(&all[first].request, pics)?;
    let why = format!(
        "this request differs from the recording: {}",
        first_difference(&all[first].request, sent)
    );
    if !lenient {
        return Err(why.into());
    }
    crate::last_word::say(format_args!("writfold: replay: {why}"));
    Ok(first)
}
