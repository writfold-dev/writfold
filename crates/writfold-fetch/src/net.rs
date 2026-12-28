//! The network: HTTP(S) through the workspace's `ureq` pin, GET only. Every
//! request is judged before it goes (the origin is listed, `robots.txt`
//! allows the path) and every redirect is judged again against the allowlist
//! and a hop budget; redirects are never followed by the client. A body is
//! read up to the cap and no further. Credentials in a URL are refused (see
//! `url`); nothing a response carries other than its status, its media type,
//! its validators and a redirect's target is looked at, and none of it is
//! logged.
use crate::fetch::{Fetch, Got, Reply};
use crate::robots;
use crate::url;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;
use tauten::cap::HttpEndpoint;
use writfold_core::crawl::{self, Robots};

/// Redirects followed for one seed (also the `RedirectPolicy::SameOriginMaxHops` cap).
pub const HOPS_CAP: u8 = 5;
const HOPS: u32 = HOPS_CAP as u32;
/// The most of a `robots.txt` that is read (RFC 9309 asks for 500 KiB).
const ROBOTS_BYTES: u64 = 512 * 1024;
const AGENT: &str = concat!("writfold-crawl/", env!("CARGO_PKG_VERSION"));

/// What an origin's `robots.txt` came to.
#[derive(Clone)]
enum File {
    Rules(String),
    Missing,
    Failed,
}

/// What `host:port` resolves to.
pub type Resolve =
    std::sync::Arc<dyn Fn(&str) -> std::io::Result<Vec<std::net::SocketAddr>> + Send + Sync>;

pub struct Net<'a> {
    agent: ureq::Agent,
    endpoints: &'a [HttpEndpoint],
    max_bytes: u64,
    files: RefCell<BTreeMap<String, File>>,
    /// The address a redirect named that the list does not hold.
    left: RefCell<Option<String>>,
}

fn header(response: &ureq::Response, name: &str) -> Option<String> {
    response.header(name).map(str::to_owned)
}

impl<'a> Net<'a> {
    pub fn new(endpoints: &'a [HttpEndpoint], max_bytes: u64, timeout_secs: u64) -> Self {
        let agent = Self::builder(timeout_secs).build();
        Self::with_agent(agent, endpoints, max_bytes)
    }

    /// The same, with every host looked up by `resolve`: the client connects
    /// to what it answers and to nothing else (#1355).
    pub fn resolving(
        endpoints: &'a [HttpEndpoint],
        max_bytes: u64,
        timeout_secs: u64,
        resolve: Resolve,
    ) -> Self {
        let builder = Self::builder(timeout_secs);
        let agent = builder.resolver(move |netloc: &str| resolve(netloc));
        Self::with_agent(agent.build(), endpoints, max_bytes)
    }

    /// The client's settings: no redirects, a user agent, the time caps.
    fn builder(timeout_secs: u64) -> ureq::AgentBuilder {
        ureq::AgentBuilder::new()
            .redirects(0)
            .user_agent(AGENT)
            .timeout_connect(Duration::from_secs(timeout_secs.min(10)))
            .timeout(Duration::from_secs(timeout_secs))
    }

    /// A fetcher over `agent` (the TLS tests give it a client that trusts a
    /// test certificate; the crawler itself trusts the web roots only).
    fn with_agent(agent: ureq::Agent, endpoints: &'a [HttpEndpoint], max_bytes: u64) -> Self {
        Self {
            agent,
            endpoints,
            max_bytes,
            files: RefCell::new(BTreeMap::new()),
            left: RefCell::new(None),
        }
    }

    /// Where a redirect that was not followed led, for a caller that judges
    /// it itself (#1339). It is in no report or record.
    pub fn left(&self) -> Option<String> {
        self.left.borrow().clone()
    }

    /// One request, redirects not followed. A status of 400 and over is a
    /// reply like any other.
    fn once(&self, key: &str, validator: Option<&str>) -> Result<ureq::Response, Got> {
        let mut request = self.agent.get(key);
        if let Some(tag) = validator {
            request = request.set("If-None-Match", tag);
        }
        match request.call() {
            Ok(response) | Err(ureq::Error::Status(_, response)) => Ok(response),
            Err(ureq::Error::Transport(t)) => Err(Got::Failed(t.kind().to_string())),
        }
    }

    /// Read a body up to `cap` bytes; `None` when it is longer.
    fn read(response: ureq::Response, cap: u64) -> Option<Vec<u8>> {
        let declared = response
            .header("content-length")
            .and_then(|v| v.trim().parse::<u64>().ok());
        if declared.is_some_and(|n| !crawl::within(n, cap)) {
            return None;
        }
        let mut body = Vec::new();
        let read = response
            .into_reader()
            .take(cap.saturating_add(1))
            .read_to_end(&mut body);
        match read {
            Ok(n) if crawl::within(u64::try_from(n).unwrap_or(u64::MAX), cap) => Some(body),
            _ => None,
        }
    }

    /// The origin's `robots.txt`, fetched once per run.
    fn file(&self, origin: &str) -> File {
        if let Some(held) = self.files.borrow().get(origin) {
            return held.clone();
        }
        let found = self.fetch_robots(origin);
        self.files
            .borrow_mut()
            .insert(origin.to_owned(), found.clone());
        found
    }

    fn fetch_robots(&self, origin: &str) -> File {
        let mut key = format!("{origin}/robots.txt");
        for hops in 0..=HOPS {
            let Ok(response) = self.once(&key, None) else {
                return File::Failed;
            };
            match response.status() {
                200..=299 => return Self::rules(response),
                300..=399 => {
                    let hop = u8::try_from(hops).unwrap_or(u8::MAX);
                    let next = header(&response, "location")
                        .and_then(|l| url::join(&key, &l).ok())
                        .filter(|k| self.redirect_permitted(k, hop));
                    match next {
                        Some(k) if crawl::follow(true, hops, HOPS) => key = k,
                        _ => return File::Failed,
                    }
                }
                400..=499 => return File::Missing,
                _ => return File::Failed,
            }
        }
        File::Failed
    }

    fn rules(response: ureq::Response) -> File {
        let mut body = Vec::new();
        let read = response
            .into_reader()
            .take(ROBOTS_BYTES)
            .read_to_end(&mut body);
        match read {
            Ok(_) => File::Rules(String::from_utf8_lossy(&body).into_owned()),
            Err(_) => File::Failed,
        }
    }

    fn listed(&self, key: &str) -> bool {
        let Some((scheme, host, port)) = url::parse_origin(url::origin(key)) else {
            return false;
        };
        let canonical = format!("{scheme}://{host}:{port}");
        self.endpoints.iter().any(|ep| ep.origin() == canonical)
    }

    /// Whether any admitted [`HttpEndpoint`] capability permits redirecting to
    /// `target` at hop `hop` under its [`tauten::cap::RedirectPolicy`] (A54).
    fn redirect_permitted(&self, target: &str, hop: u8) -> bool {
        self.endpoints
            .iter()
            .any(|ep| ep.check_redirect(target, hop).is_ok())
    }

    /// What robots.txt says about `key`'s path.
    fn robots(&self, key: &str) -> Robots {
        let origin = url::origin(key);
        match self.file(origin) {
            File::Missing => Robots::Missing,
            File::Failed => Robots::Failed,
            File::Rules(text) => match robots::allows(&text, robots::AGENT, &key[origin.len()..]) {
                true => Robots::Allows,
                false => Robots::Forbids,
            },
        }
    }
}

impl Fetch for Net<'_> {
    fn get(&self, key: &str, validator: Option<&str>) -> Got {
        let mut at = key.to_owned();
        for hops in 0..=HOPS {
            let verdict = self.robots(&at);
            if crawl::robots(verdict).is_some() {
                return Got::Robots(verdict);
            }
            let response = match self.once(&at, validator) {
                Ok(r) => r,
                Err(got) => return got,
            };
            let status = response.status();
            if !matches!(status, 301 | 302 | 303 | 307 | 308) {
                return self.reply(response, status);
            }
            let Some(next) = header(&response, "location").and_then(|l| url::join(&at, &l).ok())
            else {
                return Got::Failed("a redirect without a usable location".to_owned());
            };
            let listed = self.listed(&next);
            let hop = u8::try_from(hops).unwrap_or(u8::MAX);
            let cap_allows = self.redirect_permitted(&next, hop);
            if !crawl::follow(listed, hops, HOPS) || !cap_allows {
                if listed {
                    return Got::Hops;
                }
                *self.left.borrow_mut() = Some(next);
                return Got::Left;
            }
            at = next;
        }
        Got::Hops
    }
}

impl Net<'_> {
    fn reply(&self, response: ureq::Response, status: u16) -> Got {
        let media_type = header(&response, "content-type");
        let etag = header(&response, "etag");
        let last_modified = header(&response, "last-modified");
        let body = match status {
            200 => match Self::read(response, self.max_bytes) {
                Some(body) => body,
                None => return Got::Over,
            },
            _ => Vec::new(),
        };
        Got::Reply(Reply {
            status,
            body,
            media_type,
            etag,
            last_modified,
        })
    }
}

#[cfg(test)]
mod tests;
