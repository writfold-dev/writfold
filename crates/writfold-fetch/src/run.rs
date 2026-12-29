//! One run over the seeds. Every decision (reuse or fetch, write or conflict,
//! what time a copy reports, how the run ends) is `writfold_core::crawl`;
//! this module reads the clock, the store and the world and does the writes.
use crate::config::{Config, Seed};
use crate::fetch::{Got, Reply};
use crate::store::{self, Stored};
use std::path::Path;
use writfold_core::crawl::{self, Action, Outcome};
use writfold_core::verdict::Lifetime;
use writfold_sources::citations::{seen_of, source_token};
use writfold_sources::instant::{self, Ttl};
use writfold_sources::snapshot::{Fetch, NotTaken, SeedReport, Snapshot, layout, sha256_hex};

const BY: &str = concat!("writfold-crawl ", env!("CARGO_PKG_VERSION"));

pub struct Run<'a> {
    pub cfg: &'a Config,
    pub store: &'a Path,
    /// Where responses come from; none when offline.
    pub net: Option<&'a dyn crate::fetch::Fetch>,
    pub offline: bool,
    pub now: i64,
}

fn word(o: Outcome) -> &'static str {
    match o {
        Outcome::Kept => "kept",
        Outcome::Reused => "reused",
        Outcome::Confirmed => "confirmed",
        Outcome::Withheld => "withheld",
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

/// A seed that ended without a copy: the outcome and why, in a word.
fn stopped(seed: &Seed, outcome: Outcome, why: String) -> (Outcome, SeedReport) {
    (outcome, seed_report(seed, outcome, Some(why)))
}

impl Run<'_> {
    /// Every seed, in config order, with how it ended.
    pub fn all(&self) -> Vec<(Outcome, SeedReport)> {
        self.cfg.seeds.iter().map(|s| self.seed(s)).collect()
    }

    fn seed(&self, seed: &Seed) -> (Outcome, SeedReport) {
        let (stored, ahead) = store::newest(self.store, &seed.url, self.now);
        let (outcome, mut report) = self.decided(seed, stored);
        if ahead {
            let left = format!("a record is not taken: {}", NotTaken::Ahead.why());
            report.reason = Some(match report.reason.take() {
                Some(why) => format!("{why}; {left}"),
                None => left,
            });
        }
        (outcome, report)
    }

    fn decided(&self, seed: &Seed, stored: Option<Stored>) -> (Outcome, SeedReport) {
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
        let Some(net) = self.net else {
            return stopped(seed, Outcome::Unavailable, "no network".to_owned());
        };
        let validator = stored
            .and_then(|s| s.record.fetch.as_ref())
            .and_then(|f| f.etag.as_deref());
        match net.get(&seed.url, validator) {
            Got::Reply(reply) => self.status(seed, &reply, stored),
            Got::Robots(r) => match crawl::robots(r) {
                Some(o) => stopped(seed, o, format!("robots.txt: {r:?}")),
                None => stopped(seed, Outcome::Error, "robots.txt answered twice".to_owned()),
            },
            Got::Over => {
                let why = format!("the body is over the {} byte cap", self.cfg.max_bytes);
                stopped(seed, Outcome::Error, why)
            }
            Got::Left => {
                let why = "a redirect leaves the allowlist".to_owned();
                stopped(seed, Outcome::Denied, why)
            }
            Got::Hops => stopped(seed, Outcome::Error, "too many redirects".to_owned()),
            Got::Failed(why) => stopped(seed, Outcome::Unavailable, why),
        }
    }

    /// What a status means for the seed.
    fn status(&self, seed: &Seed, r: &Reply, stored: Option<&Stored>) -> (Outcome, SeedReport) {
        let why = format!("status {}", r.status);
        match r.status {
            200 => self.keep(seed, r),
            304 => self.not_modified(seed, r, stored),
            401 | 403 => stopped(seed, Outcome::Denied, why),
            404 | 410 => stopped(seed, Outcome::Gone, why),
            408 | 429 | 500..=599 => stopped(seed, Outcome::Unavailable, why),
            n => stopped(seed, Outcome::Error, format!("status {n} is not handled")),
        }
    }

    /// 304 reuses a copy only when its validator matches the response's.
    fn not_modified(
        &self,
        seed: &Seed,
        r: &Reply,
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
    fn keep(&self, seed: &Seed, r: &Reply) -> (Outcome, SeedReport) {
        match self.write(seed, r) {
            Ok(done) => done,
            Err(why) => (Outcome::Error, seed_report(seed, Outcome::Error, Some(why))),
        }
    }

    fn write(&self, seed: &Seed, r: &Reply) -> Result<(Outcome, SeedReport), String> {
        let body = r.body.as_slice();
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};
    use tauten::durable::SharedManualClock;
    use writfold_core::crawl::{self, Action};
    use writfold_core::verdict::Lifetime;

    #[test]
    fn shared_manual_clock_drives_deterministic_ttl_expiry() {
        let clock = SharedManualClock::at_secs(1_700_000_000);
        let held = &clock;
        let unix_secs = |c: &SharedManualClock| {
            i64::try_from(
                c.now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )
            .unwrap_or(i64::MAX)
        };
        let fetched_at = unix_secs(held);
        let ttl = Lifetime::Token(3600);
        assert_eq!(
            crawl::action(false, Some(fetched_at), ttl, unix_secs(held)),
            Action::Reuse
        );
        clock.advance(Duration::from_secs(3601));
        assert_eq!(
            crawl::action(false, Some(fetched_at), ttl, unix_secs(held)),
            Action::Fetch
        );
    }
}
