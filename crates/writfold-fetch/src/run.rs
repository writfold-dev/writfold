//! One run over the seeds. Every decision (reuse or fetch, confirmation on
//! 304 or same-bytes 200, write or conflict, what time a copy reports, how
//! the run ends) is `writfold_core::crawl`; this module reads the clock, the
//! store and the world and does the writes.
use crate::config::{Config, Seed};
use crate::fetch::{Got, Reply};
use crate::store::{self, Stored};
use std::path::Path;
use writfold_core::crawl::{self, Action, Contact, Outcome, Publish};
use writfold_core::verdict::Lifetime;
use writfold_sources::instant::{self, Ttl};
use writfold_sources::snapshot::{
    Fetch, LeftRow, NotTaken, OutcomeRow, Snapshot, confirmation_name, layout, outcome_word,
    sha256_hex,
};

const BY: &str = concat!("writfold-crawl ", env!("CARGO_PKG_VERSION"));

pub struct Run<'a> {
    pub cfg: &'a Config,
    pub store: &'a Path,
    /// Where responses come from; none when offline.
    pub net: Option<&'a dyn crate::fetch::Fetch>,
    pub offline: bool,
    pub now: i64,
}

/// The rows collected by one run: outcomes for seeds taken up, and `left`
/// for seeds not taken up (offline misses).
pub struct RunResult {
    pub outcomes: Vec<(Outcome, OutcomeRow)>,
    pub left: Vec<LeftRow>,
}

enum Step {
    Row(Outcome, OutcomeRow),
    Left(LeftRow),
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

fn row(source: &str, seed: &Seed, outcome: Outcome, reason: Option<String>) -> OutcomeRow {
    OutcomeRow {
        source: source.to_owned(),
        locator: seed.url.clone(),
        outcome: outcome_word(outcome).to_owned(),
        file: None,
        sha256: None,
        seen: None,
        reason,
    }
}

fn stopped(source: &str, seed: &Seed, outcome: Outcome, why: String) -> (Outcome, OutcomeRow) {
    (outcome, row(source, seed, outcome, Some(why)))
}

fn append_note(slot: &mut Option<String>, note: String) {
    *slot = Some(match slot.take() {
        Some(why) => format!("{why}; {note}"),
        None => note,
    });
}

impl Run<'_> {
    /// Every seed, in config order, split into examined/attempted outcomes and
    /// `left` (offline misses).
    pub fn all(&self) -> RunResult {
        let mut outcomes = Vec::new();
        let mut left = Vec::new();
        for seed in &self.cfg.seeds {
            match self.seed(seed) {
                Step::Row(outcome, r) => outcomes.push((outcome, r)),
                Step::Left(l) => left.push(l),
            }
        }
        RunResult { outcomes, left }
    }

    fn seed(&self, seed: &Seed) -> Step {
        let (stored, ahead) = store::newest(self.store, &seed.url, self.now);
        let mut step = self.decided(seed, stored);
        if ahead {
            let note = format!("a record is not taken: {}", NotTaken::Ahead.why());
            match &mut step {
                Step::Row(_, r) => append_note(&mut r.reason, note),
                Step::Left(l) => append_note(&mut l.reason, note),
            }
        }
        step
    }

    fn decided(&self, seed: &Seed, stored: Option<Stored>) -> Step {
        let life = life(seed, self.cfg.default_ttl.as_ref());
        let act = crawl::action(
            self.offline,
            stored.as_ref().map(|s| s.seen),
            life,
            self.now,
        );
        match act {
            Action::Reuse => match &stored {
                Some(s) => {
                    let (o, r) = self.reused(seed, s);
                    Step::Row(o, r)
                }
                None => Step::Row(
                    Outcome::Error,
                    row(
                        &self.cfg.source,
                        seed,
                        Outcome::Error,
                        Some("reuse without a copy".into()),
                    ),
                ),
            },
            Action::Miss => Step::Left(LeftRow {
                source: self.cfg.source.clone(),
                locator: seed.url.clone(),
                reason: Some("offline and nothing usable is stored".to_owned()),
            }),
            Action::Fetch => {
                let (o, r) = self.fetched(seed, stored.as_ref());
                Step::Row(o, r)
            }
        }
    }

    /// A stored copy, reported at the time it was fetched or last confirmed.
    fn reused(&self, seed: &Seed, stored: &Stored) -> (Outcome, OutcomeRow) {
        let contact = Contact::None;
        let outcome = crawl::after(contact);
        let at = crawl::row_seen(stored.seen, contact, self.now);
        let mut report = row(&self.cfg.source, seed, outcome, None);
        report.file = Some(stored.rel.clone());
        report.sha256 = Some(stored.record.sha256.clone());
        report.seen = at.map(instant::stamp);
        (outcome, report)
    }

    fn fetched(&self, seed: &Seed, stored: Option<&Stored>) -> (Outcome, OutcomeRow) {
        let src = &self.cfg.source;
        let Some(net) = self.net else {
            return stopped(src, seed, Outcome::Unavailable, "no network".to_owned());
        };
        let validator = stored
            .and_then(|s| s.record.fetch.as_ref())
            .and_then(|f| f.etag.as_deref());
        match net.get(&seed.url, validator) {
            Got::Reply(reply) => self.status(seed, &reply, stored),
            Got::Robots(r) => match crawl::robots(r) {
                Some(o) => stopped(src, seed, o, format!("robots.txt: {r:?}")),
                None => stopped(
                    src,
                    seed,
                    Outcome::Error,
                    "robots.txt answered twice".to_owned(),
                ),
            },
            Got::Over => {
                let why = format!("the body is over the {} byte cap", self.cfg.max_bytes);
                stopped(src, seed, Outcome::Error, why)
            }
            Got::Left => stopped(
                src,
                seed,
                Outcome::Denied,
                "a redirect leaves the allowlist".to_owned(),
            ),
            Got::Hops => stopped(src, seed, Outcome::Error, "too many redirects".to_owned()),
            Got::Failed(why) => stopped(src, seed, Outcome::Unavailable, why),
        }
    }

    /// What a status means for the seed.
    fn status(&self, seed: &Seed, r: &Reply, stored: Option<&Stored>) -> (Outcome, OutcomeRow) {
        let src = &self.cfg.source;
        let why = format!("status {}", r.status);
        match r.status {
            200 => self.keep_or_confirm(seed, r, stored),
            304 => self.not_modified(seed, r, stored),
            401 | 403 => stopped(src, seed, Outcome::Denied, why),
            404 | 410 => stopped(src, seed, Outcome::Gone, why),
            408 | 429 | 500..=599 => stopped(src, seed, Outcome::Unavailable, why),
            n => stopped(
                src,
                seed,
                Outcome::Error,
                format!("status {n} is not handled"),
            ),
        }
    }

    /// 304 confirms a stored copy only when its validator matches the response's.
    fn not_modified(
        &self,
        seed: &Seed,
        r: &Reply,
        stored: Option<&Stored>,
    ) -> (Outcome, OutcomeRow) {
        let same = stored.is_some_and(|s| {
            let held = s.record.fetch.as_ref().and_then(|f| f.etag.as_ref());
            held.is_some() && held == r.etag.as_ref()
        });
        let contact = Contact::NotModified(same);
        if crawl::confirms(contact)
            && let Some(s) = stored
        {
            return self.confirm(seed, s, contact, r, "not-modified");
        }
        stopped(
            &self.cfg.source,
            seed,
            Outcome::Error,
            "304 without a matching copy".into(),
        )
    }

    /// 200: confirm an existing copy if its digest matches; else store new bytes.
    fn keep_or_confirm(
        &self,
        seed: &Seed,
        r: &Reply,
        stored: Option<&Stored>,
    ) -> (Outcome, OutcomeRow) {
        let sha = sha256_hex(r.body.as_slice());
        if let Some(s) = stored {
            let contact = Contact::Body(s.record.sha256 == sha);
            if crawl::confirms(contact) {
                return self.confirm(seed, s, contact, r, "same-bytes");
            }
        }
        match self.write(seed, r, &sha) {
            Ok(done) => done,
            Err(why) => stopped(&self.cfg.source, seed, Outcome::Error, why),
        }
    }

    /// Write a confirmation record beside the stored copy, leaving the first
    /// record and the body untouched (#1618).
    fn confirm(
        &self,
        seed: &Seed,
        stored: &Stored,
        contact: Contact,
        r: &Reply,
        how: &str,
    ) -> (Outcome, OutcomeRow) {
        match self.write_confirmation(seed, stored, contact, r, how) {
            Ok(done) => done,
            Err(why) => stopped(&self.cfg.source, seed, Outcome::Error, why),
        }
    }

    fn write_confirmation(
        &self,
        seed: &Seed,
        stored: &Stored,
        contact: Contact,
        r: &Reply,
        how: &str,
    ) -> Result<(Outcome, OutcomeRow), String> {
        let outcome = crawl::after(contact);
        let at = crawl::seen_after(stored.seen, contact, self.now);
        let row_at = crawl::row_seen(stored.seen, contact, self.now);
        let taken = instant::stamp(at);
        let old = stored.record.fetch.as_ref();
        let mut record = Snapshot::new(
            &stored.record.file,
            &stored.record.sha256,
            stored.record.bytes,
            &self.cfg.source,
            &seed.url,
            &taken,
        );
        record.by = Some(BY.to_owned());
        record.fetch = Some(Fetch {
            media_type: r
                .media_type
                .clone()
                .or_else(|| old.and_then(|f| f.media_type.clone())),
            etag: r.etag.clone().or_else(|| old.and_then(|f| f.etag.clone())),
            last_modified: r
                .last_modified
                .clone()
                .or_else(|| old.and_then(|f| f.last_modified.clone())),
            confirmed: Some(how.to_owned()),
        });
        let bytes = record.to_bytes();
        let conf_name = confirmation_name(&stored.record.file, &taken)
            .ok_or_else(|| "could not derive confirmation filename".to_owned())?;
        let conf_path = self.store.join(&stored.rel).with_file_name(&conf_name);
        match crawl::publish(store::held(&conf_path, &bytes)?) {
            Publish::Write => store::create_new(&conf_path, &bytes)?,
            Publish::Keep => {}
            Publish::Conflict => {
                return Err("the confirmation record path holds another record".to_owned());
            }
        }
        let mut report = row(&self.cfg.source, seed, outcome, None);
        report.file = Some(stored.rel.clone());
        report.sha256 = Some(stored.record.sha256.clone());
        report.seen = row_at.map(instant::stamp);
        Ok((outcome, report))
    }

    fn write(&self, seed: &Seed, r: &Reply, sha: &str) -> Result<(Outcome, OutcomeRow), String> {
        let body = r.body.as_slice();
        let name = format!("body{}", extension(r.media_type.as_deref()));
        let taken = instant::stamp(self.now);
        let mut record = Snapshot::new(
            &name,
            sha,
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
            confirmed: None,
        });
        let bytes = record.to_bytes();
        let rel = layout(&taken, &self.cfg.source, &seed.url, &name, sha);
        let path = self.store.join(&rel);
        let prov = self
            .store
            .join(format!("{rel}{}", writfold_sources::snapshot::SUFFIX));
        let same = Snapshot::parse(&bytes).is_some_and(|p| p.sha256 == sha);
        let held = store::held(&path, body)?;
        let outcome = crawl::stored(same, held);
        if outcome == Outcome::Kept {
            self.publish(&path, body, &prov, &bytes, sha)?;
        }
        let mut report = row(
            &self.cfg.source,
            seed,
            outcome,
            (outcome != Outcome::Kept).then(|| "the path holds other bytes".to_owned()),
        );
        if outcome == Outcome::Kept {
            report.file = Some(rel);
            report.sha256 = Some(sha.to_owned());
            report.seen = crawl::seen(Action::Fetch, None, self.now).map(instant::stamp);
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
        if crawl::publish(store::held(path, body)?) == Publish::Write {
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
