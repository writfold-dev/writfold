//! A recording of the provider's exchanges (#470): `--record FILE` writes
//! each request and response as one JSON line with secrets taken out, and
//! `--replay-provider FILE` serves them back with no network and no key,
//! so one keyed session becomes a fixture.
//!
//! Redaction runs on the way in and again on the way to the file: the API
//! key, anything shaped like one, a bearer token, and every value of the
//! environment that is long enough to be a secret rather than a word. No
//! header is written at all, so `Authorization` is never in a recording.
//! A response is kept as text (lossy for bytes that are not UTF-8).
use super::transport::{Endpoint, Got, Secret};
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
    Replay(Arc<Mutex<Vec<Exchange>>>),
}

pub struct Exchange {
    request: String,
    response: String,
    cut: Option<String>,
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
                .map_err(|_| format!("the recording's line {} is not JSON", at + 1))?;
            let text = |key: &str| value[key].as_str().map(str::to_owned);
            let (Some(request), Some(response)) = (text("request"), text("response")) else {
                return Err(format!("the recording's line {} has no exchange", at + 1));
            };
            all.push(Exchange {
                request,
                response,
                cut: text("cut"),
                error: text("error"),
                used: false,
            });
        }
        Ok(Tape::Replay(Arc::new(Mutex::new(all))))
    }

    pub fn replaying(&self) -> bool {
        matches!(self, Tape::Replay(_))
    }

    /// One exchange: live (and recorded), or from the recording. A request
    /// is matched by its redacted bytes; failing that, the next one not yet
    /// served, so a replay under another environment still runs in order.
    pub fn post(
        &self,
        endpoint: &Endpoint,
        body: &str,
        cancel: &AtomicBool,
    ) -> Result<Got, String> {
        match self {
            Tape::Off => endpoint.post(body, cancel),
            Tape::Record(file) => {
                let got = endpoint.post(body, cancel);
                self.write(file, &endpoint.key, body, &got);
                got
            }
            Tape::Replay(all) => {
                let sent = redact(body, None);
                let mut all = all.lock().map_err(|_| "the recording is unavailable")?;
                let at = all
                    .iter()
                    .position(|e| !e.used && e.request == sent)
                    .or_else(|| all.iter().position(|e| !e.used))
                    .ok_or("the recording has no exchange left for this request")?;
                let one = &mut all[at];
                one.used = true;
                match &one.error {
                    Some(why) => Err(why.clone()),
                    None => Ok(Got {
                        body: one.response.clone().into_bytes(),
                        cut: one.cut.clone(),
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
        got: &Result<Got, String>,
    ) {
        let clean = |text: &str| redact(text, Some(key));
        let line = match got {
            Ok(got) => json!({"request": clean(body),
                "response": clean(&String::from_utf8_lossy(&got.body)),
                "cut": got.cut.as_deref().map(clean)}),
            Err(why) => json!({"request": clean(body), "response": "", "error": clean(why)}),
        };
        if let Ok(mut file) = file.lock() {
            let _ = writeln!(file, "{line}").and_then(|()| file.sync_data());
        }
    }
}

/// `text` with the key, key-shaped words, a bearer token and the long
/// values of the environment taken out.
pub fn redact(text: &str, key: Option<&Secret>) -> String {
    let mut text = key.map_or_else(|| text.to_owned(), |key| key.scrub(text));
    let mut values: Vec<String> = std::env::vars()
        .map(|(_, value)| value)
        .filter(|value| value.len() >= SECRET_MIN)
        .collect();
    values.sort_by_key(|value| std::cmp::Reverse(value.len()));
    values.dedup();
    for value in values {
        text = text.replace(&value, "[env]");
    }
    let mut out = String::new();
    let mut after_bearer = false;
    for (n, word) in text.split(' ').enumerate() {
        if n > 0 {
            out.push(' ');
        }
        out.push_str(if after_bearer { "[key]" } else { word });
        after_bearer = word.eq_ignore_ascii_case("bearer");
    }
    out
}
