//! A world file: the responses a fetch gets and the clock, for tests and
//! rehearsals. No network is opened for a URL the world names.
//!
//! ```json
//! { "now": "2026-12-19T09:14:00Z",
//!   "responses": { "https://example.org/spec/v2":
//!     { "status": 200, "body": "text", "media_type": "text/html", "etag": "\"a1\"" } } }
//! ```
use serde::Deserialize;
use std::collections::BTreeMap;
use writfold_fetch::fetch::{Fetch, Got, Reply};
use writfold_fetch::url;
use writfold_sources::instant;

#[derive(Deserialize)]
pub struct Response {
    pub status: u16,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
}

#[tauten::persisted]
#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    now: Option<String>,
    #[serde(default)]
    responses: BTreeMap<String, Response>,
}

pub struct World {
    /// The run's clock, when the world fixes it.
    pub now: Option<i64>,
    responses: BTreeMap<String, Response>,
}

impl World {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let raw: Raw = serde_json::from_slice(bytes).map_err(|e| format!("world: {e}"))?;
        let now = match raw.now {
            Some(t) => {
                Some(instant::parse(&t).ok_or_else(|| format!("world: now {t:?} is not a time"))?)
            }
            None => None,
        };
        let mut responses = BTreeMap::new();
        for (raw_url, response) in raw.responses {
            responses.insert(url::key(&raw_url)?, response);
        }
        Ok(Self { now, responses })
    }
}

impl Fetch for World {
    fn get(&self, key: &str, _validator: Option<&str>) -> Got {
        match self.responses.get(key) {
            Some(r) => Got::Reply(Reply {
                status: r.status,
                body: r.body.clone().into_bytes(),
                media_type: r.media_type.clone(),
                etag: r.etag.clone(),
                last_modified: r.last_modified.clone(),
            }),
            None => Got::Failed("no response".to_owned()),
        }
    }
}
