use super::*;
use crate::report::prepare;
use crate::report::record::{Kind, Record, Sighting, Source};
use std::path::PathBuf;
use writfold_runtime::testdir::Dir;

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

const ID: &str = "3fa9c1d2e07b44aa";
const AT: &str = "https://github.com/writfold-dev/writfold/issues/7";

fn record() -> Record {
    Record {
        id: ID.to_owned(),
        state: State::Draft,
        by: "agent".to_owned(),
        about: "search".to_owned(),
        source: Source::Builtin,
        kind: Kind::Bug,
        title: "a row is missing".to_owned(),
        expected: "14 rows".to_owned(),
        got: "9 rows".to_owned(),
        repro: String::new(),
        harness: "writfold-agent".to_owned(),
        model: "m".to_owned(),
        platform: "linux x86_64".to_owned(),
        seen: vec![Sighting {
            session: Some("s".to_owned()),
            at: "2026-12-23T00:00:00Z".to_owned(),
            writfold: "0".to_owned(),
        }],
        replaced: Vec::new(),
        issue: None,
    }
}

fn store(
    name: &str,
    record: &Record,
) -> std::result::Result<(Dir, Drafts), Box<dyn std::error::Error>> {
    let dir = Dir::new(&format!("send-{name}"))?;
    let drafts = Drafts::new(&dir.join("state"));
    drafts.save(record)?;
    Ok((dir, drafts))
}

fn no_list() -> Deny {
    Deny {
        audience: "public".to_owned(),
        path: None,
        rules: Vec::new(),
    }
}

mod client;

/// A tracker that records what it was asked, and the draft's state as each
/// request arrived.
struct Fake {
    drafts: Drafts,
    asked: Vec<(String, State)>,
    holds: Option<String>,
    /// The request that fails, and how.
    fails: Option<(&'static str, Unreached)>,
    /// Words changed while the tracker is searched, as another session would.
    rewords: bool,
    /// What the issue reads as, when not as what was posted.
    reads: Option<(String, String)>,
    posted: Option<(String, String)>,
}

impl Fake {
    fn new(drafts: &Drafts) -> Self {
        Fake {
            drafts: drafts.clone(),
            asked: Vec::new(),
            holds: None,
            fails: None,
            rewords: false,
            reads: None,
            posted: None,
        }
    }

    fn take(&mut self, what: &str) -> std::result::Result<(), Unreached> {
        let state = self.drafts.load(ID).ok().flatten().map(|r| r.state);
        self.asked
            .push((what.to_owned(), state.unwrap_or(State::Dropped)));
        match &self.fails {
            Some((at, why)) if what.starts_with(at) => Err(why.clone()),
            Some(_) | None => Ok(()),
        }
    }
}

impl Tracker for Fake {
    fn name(&self) -> &str {
        crate::report::TRACKER
    }

    fn find(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached> {
        self.take(&format!("find {fingerprint}"))?;
        if self.rewords
            && let Ok(Some(mut record)) = self.drafts.load(ID)
        {
            record.got = "other words".to_owned();
            drop(self.drafts.save(&record));
        }
        Ok(self.holds.clone())
    }

    fn newest(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached> {
        self.take(&format!("newest {fingerprint}"))?;
        Ok(self.holds.clone())
    }

    fn create(&mut self, title: &str, body: &str) -> std::result::Result<String, Unreached> {
        self.take("create")?;
        self.posted = Some((title.to_owned(), body.to_owned()));
        Ok(AT.to_owned())
    }

    fn read(&mut self, _address: &str) -> std::result::Result<(String, String), Unreached> {
        self.take("read")?;
        Ok((self.reads.clone())
            .or_else(|| self.posted.clone())
            .unwrap_or_default())
    }
}

fn down() -> Unreached {
    Unreached::Failed("down".to_owned())
}

fn state(drafts: &Drafts) -> Option<State> {
    drafts.load(ID).ok().flatten().map(|r| r.state)
}

#[test]
fn what_leaves_is_what_was_shown_and_sending_is_recorded_first() -> TestResult {
    let (_dir, drafts) = store("posted", &record())?;
    let deny = no_list();
    let shown = prepare(&drafts, ID, &deny)?;
    let mut tracker = Fake::new(&drafts);
    let answer = (Some(shown.digest.as_str()), Standing::Ask, &deny);
    let out = send(&drafts, ID, answer, &mut tracker)?;
    assert_eq!(
        out,
        Sent::Posted {
            issue: AT.to_owned()
        }
    );
    assert_eq!(tracker.posted, Some((shown.title, shown.body)));
    let asked: Vec<(&str, State)> = (tracker.asked.iter())
        .map(|(what, at)| (what.as_str(), *at))
        .collect();
    assert_eq!(
        asked,
        [
            ("find 3fa9c1d2e07b44aa", State::Draft),
            ("create", State::Sending),
            ("read", State::Sending),
        ]
    );
    assert_eq!(state(&drafts), Some(State::Sent));
    // It is closed: nothing leaves a second time.
    let again = send(&drafts, ID, answer, &mut tracker)?;
    assert!(matches!(again, Sent::Not(Verdict::Refuse(_))), "{again:?}");
    assert_eq!(tracker.asked.len(), 3);
    Ok(())
}

#[test]
fn without_an_answer_for_these_bytes_nothing_is_asked_of_the_tracker() -> TestResult {
    let mut secret = record();
    secret.replaced = vec![("secret".to_owned(), 1)];
    let mut theirs = record();
    theirs.source = Source::Mcp;
    let deny = no_list();
    for (name, record, standing) in [
        ("ask", record(), Standing::Ask),
        ("off", record(), Standing::Off),
        ("held-secret", secret, Standing::Held),
        ("theirs", theirs, Standing::Ask),
    ] {
        let (_dir, drafts) = store(name, &record)?;
        let mut tracker = Fake::new(&drafts);
        for answer in [None, Some("0000")] {
            let out = send(&drafts, ID, (answer, standing, &deny), &mut tracker)?;
            assert!(matches!(out, Sent::Not(_)), "{name}: {out:?}");
        }
        assert!(tracker.asked.is_empty(), "{name}");
        assert_eq!(state(&drafts), Some(State::Draft), "{name}");
    }
    Ok(())
}

/// One send of the answered draft against `tracker`.
fn answered(
    drafts: &Drafts,
    tracker: &mut Fake,
) -> std::result::Result<Sent, Box<dyn std::error::Error>> {
    let deny = no_list();
    let digest = prepare(drafts, ID, &deny)?.digest;
    let answer = (Some(digest.as_str()), Standing::Ask, &deny);
    Ok(send(drafts, ID, answer, tracker)?)
}

fn issue(drafts: &Drafts) -> Option<String> {
    drafts.load(ID).ok().flatten().and_then(|r| r.issue)
}

#[test]
fn a_match_and_what_asked_nothing_post_nothing_and_never_pass_through_sending() -> TestResult {
    for (name, holds, fails, want) in [
        ("match", Some(AT), None, State::Known),
        ("search-down", None, Some(("find", down())), State::Draft),
        (
            "no-client",
            None,
            Some(("find", Unreached::NoClient)),
            State::Opened,
        ),
        (
            "create-unstarted",
            None,
            Some(("create", Unreached::NotStarted("no".to_owned()))),
            State::Draft,
        ),
        (
            "create-signed-out",
            None,
            Some(("create", Unreached::NoClient)),
            State::Draft,
        ),
    ] {
        let (_dir, drafts) = store(name, &record())?;
        let mut tracker = Fake::new(&drafts);
        tracker.holds = holds.map(str::to_owned);
        tracker.fails = fails;
        let out = answered(&drafts, &mut tracker)?;
        assert_eq!(tracker.posted, None, "{name}: {out:?}");
        assert_eq!(state(&drafts), Some(want), "{name}: {out:?}");
        // A draft the tracker holds, or that was not asked about, was never
        // said to be sending.
        assert_eq!(
            tracker.asked.first().map(|a| a.1),
            Some(State::Draft),
            "{name}"
        );
    }
    Ok(())
}

/// A timeout, a signal, a failed exit or no printed address may all come
/// after the tracker took the issue.
#[test]
fn a_create_that_may_have_reached_the_tracker_stays_sending() -> TestResult {
    let (_dir, drafts) = store("create-down", &record())?;
    let mut tracker = Fake::new(&drafts);
    tracker.fails = Some(("create", down()));
    let out = answered(&drafts, &mut tracker)?;
    assert_eq!(
        out,
        Sent::Unconfirmed {
            issue: None,
            why: "down".to_owned()
        }
    );
    assert_eq!(state(&drafts), Some(State::Sending));
    let again = answered(&drafts, &mut tracker)?;
    assert!(matches!(again, Sent::Not(Verdict::Refuse(_))), "{again:?}");
    Ok(())
}

#[test]
fn words_changed_after_they_were_read_are_not_posted() -> TestResult {
    let (_dir, drafts) = store("reworded", &record())?;
    let mut tracker = Fake::new(&drafts);
    tracker.rewords = true;
    assert!(answered(&drafts, &mut tracker).is_err());
    assert_eq!(tracker.posted, None);
    assert_eq!(state(&drafts), Some(State::Draft));
    Ok(())
}

#[test]
fn an_issue_that_cannot_be_read_back_is_looked_at_by_its_address() -> TestResult {
    let (_dir, drafts) = store("unread", &record())?;
    let mut tracker = Fake::new(&drafts);
    tracker.fails = Some(("read", down()));
    let out = answered(&drafts, &mut tracker)?;
    assert!(
        matches!(out, Sent::Unconfirmed { issue: Some(_), .. }),
        "{out:?}"
    );
    assert_eq!(state(&drafts), Some(State::Sending));
    assert_eq!(issue(&drafts).as_deref(), Some(AT));
    // Still unreadable: nothing is concluded, and no search stands in.
    let looked = settle(&drafts, ID, &mut tracker)?;
    assert!(matches!(looked, Settled::NotYet { .. }), "{looked:?}");
    assert_eq!(state(&drafts), Some(State::Sending));
    tracker.fails = None;
    let looked = settle(&drafts, ID, &mut tracker)?;
    assert_eq!(
        looked,
        Settled::Sent {
            issue: AT.to_owned()
        }
    );
    assert!(
        tracker
            .asked
            .iter()
            .all(|(what, _)| !what.starts_with("newest"))
    );
    Ok(())
}

#[test]
fn without_an_address_the_newest_issues_are_listed_and_not_searched() -> TestResult {
    for (name, fails, holds, want, after) in [
        (
            "listed",
            None,
            Some(AT),
            Settled::Sent {
                issue: AT.to_owned(),
            },
            State::Sent,
        ),
        ("absent", None, None, Settled::Waits, State::Draft),
        (
            "unlisted",
            Some(("newest", down())),
            None,
            Settled::NotYet {
                why: "down".to_owned(),
            },
            State::Sending,
        ),
    ] {
        let (_dir, drafts) = store(name, &record())?;
        let mut tracker = Fake::new(&drafts);
        tracker.fails = Some(("create", down()));
        answered(&drafts, &mut tracker)?;
        tracker.asked.clear();
        tracker.fails = fails;
        tracker.holds = holds.map(str::to_owned);
        assert_eq!(settle(&drafts, ID, &mut tracker)?, want, "{name}");
        assert_eq!(state(&drafts), Some(after), "{name}");
        let asked: Vec<&str> = tracker.asked.iter().map(|a| a.0.as_str()).collect();
        assert_eq!(asked, [format!("newest {ID}")], "{name}");
    }
    Ok(())
}

#[test]
fn an_issue_that_reads_otherwise_is_sent_and_said_to_differ() -> TestResult {
    let (_dir, drafts) = store("differs", &record())?;
    let mut tracker = Fake::new(&drafts);
    tracker.reads = Some(("search: a row".to_owned(), "other text".to_owned()));
    let out = answered(&drafts, &mut tracker)?;
    assert_eq!(
        out,
        Sent::Differs {
            issue: AT.to_owned()
        }
    );
    assert_eq!(state(&drafts), Some(State::Sent));
    Ok(())
}

#[test]
fn an_address_too_long_for_github_holds_the_title_alone() -> TestResult {
    for (size, whole) in [(100, true), (9_000, false)] {
        let mut long = record();
        long.got = "x ".repeat(size);
        let (_dir, drafts) = store("long", &long)?;
        let mut tracker = Fake::new(&drafts);
        tracker.fails = Some(("find", Unreached::NoClient));
        let out = answered(&drafts, &mut tracker)?;
        let Sent::Browser {
            address,
            whole: held,
        } = out
        else {
            return Err(format!("{out:?}").into());
        };
        assert!(address.starts_with("https://github.com/writfold-dev/writfold/issues/new?"));
        assert!(address.contains("title=search%3A%20a%20row"), "{address}");
        assert_eq!((held, address.contains("&body=")), (whole, whole));
        assert!(address.len() <= 8_000);
    }
    Ok(())
}
