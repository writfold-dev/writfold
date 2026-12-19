//! One run over the seeds. Every decision (reuse or fetch, write or conflict,
//! what time a copy reports, how the run ends) is `writfold_core::crawl`;
//! this module reads the clock, the store and the world and does the writes.
use crate::config::{Config, Seed};
use crate::store::{self, Stored};
use crate::world::{Response, World};
use std::path::Path;
use writfold_core::crawl::{self, Action, Outcome};
use writfold_core::verdict::Lifetime;
use writfold_sources::citations::{seen_of, source_token};
use writfold_sources::instant::{self, Ttl};
use writfold_sources::snapshot::{Fetch, SeedReport, Snapshot, layout, sha256_hex};

const BY: &str = concat!("writfold-crawl ", env!("CARGO_PKG_VERSION"));

pub struct Run<'a> {
    pub cfg: &'a Config,
    pub store: &'a Path,
    pub world: Option<&'a World>,
    pub offline: bool,
    pub now: i64,
}

fn word(o: Outcome) -> &'static str {
    match o {
        Outcome::Kept => "kept",
        Outcome::Reused => "reused",
        Outcome::Unavailable => "unavailable",
        Outcome::Denied => "denied",
        Outcome::Gone => "gone",
        Outcome::NotExamined => "not_examined",
        Outcome::Error => "error",
    }
}

fn life(seed: &Seed, default: Option<&String>) -> Lifetime<i64> {
    let (text, token) = match (&seed.ttl, default) {
        (Some(t), _) => (t, true),
        (None, Some(t)) => (t, false),
        (None, None) => return Lifetime::Never,
    };
    match instant::ttl(Some(text)) {
        Some(Ttl::Seconds(s)) if token => Lifetime::Token(s),
        Some(Ttl::Seconds(s)) => Lifetime::Default(s),
        _ => Lifetime::Never,
    }
}

fn extension(media: Option<&str>) -> &'static str {
    match media.map(|m| m.split(';').next().unwrap_or_default().trim()) {
        Some("text/html") => ".html",
        Some("text/plain") => ".txt",
        Some("text/markdown") => ".md",
        Some("application/json") => ".json",
        _ => "",
    }
}

fn seed_report(seed: &Seed, outcome: Outcome, reason: Option<String>) -> SeedReport {
    SeedReport {
        locator: seed.url.clone(),
        outcome: word(outcome).to_owned(),
        file: None,
        sha256: None,
        seen: None,
        cite: None,
        reason,
    }
}

impl Run<'_> {
    /// Every seed, in config order, with how it ended.
    pub fn all(&self) -> Vec<(Outcome, SeedReport)> {
        self.cfg.seeds.iter().map(|s| self.seed(s)).collect()
    }

    fn seed(&self, seed: &Seed) -> (Outcome, SeedReport) {
        let stored = store::newest(self.store, &seed.url);
        let life = life(seed, self.cfg.default_ttl.as_ref());
        let act = crawl::action(
            self.offline,
            stored.as_ref().map(|s| s.seen),
            life,
            self.now,
        );
        match act {
            Action::Reuse => match &stored {
                Some(s) => self.reused(seed, s),
                None => (
                    Outcome::Error,
                    seed_report(seed, Outcome::Error, Some("reuse without a copy".into())),
                ),
            },
            Action::Miss => {
                let why = Some("offline and nothing usable is stored".to_owned());
                (
                    Outcome::NotExamined,
                    seed_report(seed, Outcome::NotExamined, why),
                )
            }
            Action::Fetch => self.fetched(seed, stored.as_ref()),
        }
    }

    /// A stored copy, reported at the time it was fetched.
    fn reused(&self, seed: &Seed, stored: &Stored) -> (Outcome, SeedReport) {
        let at = crawl::seen(Action::Reuse, Some(stored.seen), self.now);
        let mut report = seed_report(seed, Outcome::Reused, None);
        report.file = Some(stored.rel.clone());
        report.sha256 = Some(stored.record.sha256.clone());
        self.cited(&mut report, at);
        (Outcome::Reused, report)
    }

    fn cited(&self, report: &mut SeedReport, at: Option<i64>) {
        let Some(at) = at else { return };
        let taken = instant::stamp(at);
        report.seen = Some(taken.clone());
        let token = seen_of(&taken)
            .and_then(|s| source_token(&self.cfg.source, &report.locator, &s, None).ok());
        report.cite = token;
    }

    fn fetched(&self, seed: &Seed, stored: Option<&Stored>) -> (Outcome, SeedReport) {
        let Some(response) = self.world.and_then(|w| w.get(&seed.url)) else {
            let why = Some("no response".to_owned());
            return (
                Outcome::Unavailable,
                seed_report(seed, Outcome::Unavailable, why),
            );
        };
        match response.status {
            200 => self.keep(seed, response),
            304 => self.not_modified(seed, response, stored),
            401 | 403 => (
                Outcome::Denied,
                seed_report(
                    seed,
                    Outcome::Denied,
                    Some(format!("status {}", response.status)),
                ),
            ),
            404 | 410 => (
                Outcome::Gone,
                seed_report(
                    seed,
                    Outcome::Gone,
                    Some(format!("status {}", response.status)),
                ),
            ),
            408 | 429 | 500..=599 => (
                Outcome::Unavailable,
                seed_report(
                    seed,
                    Outcome::Unavailable,
                    Some(format!("status {}", response.status)),
                ),
            ),
            n => (
                Outcome::Error,
                seed_report(
                    seed,
                    Outcome::Error,
                    Some(format!("status {n} is not handled")),
                ),
            ),
        }
    }

    /// 304 reuses a copy only when its validator matches the response's.
    fn not_modified(
        &self,
        seed: &Seed,
        r: &Response,
        stored: Option<&Stored>,
    ) -> (Outcome, SeedReport) {
        let matching = stored.filter(|s| {
            let held = s.record.fetch.as_ref().and_then(|f| f.etag.as_ref());
            held.is_some() && held == r.etag.as_ref()
        });
        match matching {
            Some(s) => self.reused(seed, s),
            None => (
                Outcome::Error,
                seed_report(
                    seed,
                    Outcome::Error,
                    Some("304 without a matching copy".into()),
                ),
            ),
        }
    }

    /// A 200: hash the body, write it and its record create-new, and report.
    fn keep(&self, seed: &Seed, r: &Response) -> (Outcome, SeedReport) {
        match self.write(seed, r) {
            Ok(done) => done,
            Err(why) => (Outcome::Error, seed_report(seed, Outcome::Error, Some(why))),
        }
    }

    fn write(&self, seed: &Seed, r: &Response) -> Result<(Outcome, SeedReport), String> {
        let body = r.body.as_bytes();
        let sha = sha256_hex(body);
        let name = format!("body{}", extension(r.media_type.as_deref()));
        let taken = instant::stamp(self.now);
        let mut record = Snapshot::new(
            &name,
            &sha,
            body.len() as u64,
            &self.cfg.source,
            &seed.url,
            &taken,
        );
        record.by = Some(BY.to_owned());
        record.fetch = Some(Fetch {
            media_type: r.media_type.clone(),
            etag: r.etag.clone(),
            last_modified: r.last_modified.clone(),
        });
        let bytes = record.to_bytes();
        let rel = layout(&taken, &self.cfg.source, &seed.url, &name, &sha);
        let path = self.store.join(&rel);
        let prov = self
            .store
            .join(format!("{rel}{}", writfold_sources::snapshot::SUFFIX));
        let same = Snapshot::parse(&bytes).is_some_and(|p| p.sha256 == sha);
        let held = store::held(&path, body)?;
        let outcome = crawl::stored(same, held);
        if outcome == Outcome::Kept {
            self.publish(&path, body, &prov, &bytes, &sha)?;
        }
        let mut report = seed_report(
            seed,
            outcome,
            (outcome != Outcome::Kept).then(|| "the path holds other bytes".to_owned()),
        );
        if outcome == Outcome::Kept {
            report.file = Some(rel);
            report.sha256 = Some(sha);
            self.cited(&mut report, crawl::seen(Action::Fetch, None, self.now));
        }
        Ok((outcome, report))
    }

    /// Body first, then its record; a path that already holds the same
    /// bytes is kept, and so is a record already naming them.
    fn publish(
        &self,
        path: &Path,
        body: &[u8],
        prov: &Path,
        record: &[u8],
        sha: &str,
    ) -> Result<(), String> {
        if crawl::publish(store::held(path, body)?) == crawl::Publish::Write {
            store::create_new(path, body)?;
        }
        match store::held(prov, record)? {
            writfold_core::crawl::Held::Absent => store::create_new(prov, record),
            writfold_core::crawl::Held::Same => Ok(()),
            writfold_core::crawl::Held::Other => {
                let named = std::fs::read(prov)
                    .ok()
                    .and_then(|b| writfold_sources::snapshot::named(&b));
                match named.as_deref() == Some(sha) {
                    true => Ok(()),
                    false => Err("the record path holds another record".to_owned()),
                }
            }
        }
    }
}
