use super::*;
use crate::report::prepare;
use crate::report::record::{Kind, Record, Sighting, Source};
use std::os::unix::fs::PermissionsExt as _;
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

/// A tracker that records what it was asked, and the draft's state as each
/// request arrived.
struct Fake {
    drafts: Drafts,
    asked: Vec<(String, State)>,
    holds: Option<String>,
    fails: Option<&'static str>,
    posted: Option<(String, String)>,
}

impl Fake {
    fn new(drafts: &Drafts) -> Self {
        Fake {
            drafts: drafts.clone(),
            asked: Vec::new(),
            holds: None,
            fails: None,
            posted: None,
        }
    }

    fn take(&mut self, what: &str) -> std::result::Result<(), Unreached> {
        let state = self.drafts.load(ID).ok().flatten().map(|r| r.state);
        self.asked
            .push((what.to_owned(), state.unwrap_or(State::Dropped)));
        match self.fails {
            Some("client") => Err(Unreached::NoClient),
            Some(at) if what.starts_with(at) => Err(Unreached::Failed("down".to_owned())),
            Some(_) | None => Ok(()),
        }
    }
}

impl Tracker for Fake {
    fn find(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached> {
        self.take(&format!("find {fingerprint}"))?;
        Ok(self.holds.clone())
    }

    fn create(&mut self, title: &str, body: &Path) -> std::result::Result<String, Unreached> {
        self.take("create")?;
        let body = std::fs::read_to_string(body).unwrap_or_default();
        self.posted = Some((title.to_owned(), body));
        Ok(AT.to_owned())
    }

    fn read(&mut self, _address: &str) -> std::result::Result<(String, String), Unreached> {
        self.take("read")?;
        Ok(self.posted.clone().unwrap_or_default())
    }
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
            ("find 3fa9c1d2e07b44aa", State::Sending),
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

#[test]
fn a_match_a_failure_and_no_client_post_nothing() -> TestResult {
    let deny = no_list();
    for (name, holds, fails, want) in [
        ("match", Some(AT), None, State::Known),
        ("search-down", None, Some("find"), State::Draft),
        ("create-down", None, Some("create"), State::Draft),
        ("no-client", None, Some("client"), State::Opened),
    ] {
        let (_dir, drafts) = store(name, &record())?;
        let digest = prepare(&drafts, ID, &deny)?.digest;
        let mut tracker = Fake::new(&drafts);
        tracker.holds = holds.map(str::to_owned);
        tracker.fails = fails;
        let out = send(
            &drafts,
            ID,
            (Some(&digest), Standing::Ask, &deny),
            &mut tracker,
        )?;
        assert_eq!(tracker.posted, None, "{name}: {out:?}");
        assert_eq!(state(&drafts), Some(want), "{name}: {out:?}");
        if let Sent::Browser { address } = out {
            assert!(address.starts_with("https://github.com/writfold-dev/writfold/issues/new?"));
            assert!(address.contains("title=search%3A%20a%20row"), "{address}");
        }
    }
    Ok(())
}

#[test]
fn a_post_that_cannot_be_read_back_stays_sending_until_the_tracker_is_looked_at() -> TestResult {
    let deny = no_list();
    for (holds, want) in [(Some(AT), State::Sent), (None, State::Draft)] {
        let (_dir, drafts) = store("unread", &record())?;
        let digest = prepare(&drafts, ID, &deny)?.digest;
        let mut tracker = Fake::new(&drafts);
        tracker.fails = Some("read");
        let answer = (Some(digest.as_str()), Standing::Ask, &deny);
        let out = send(&drafts, ID, answer, &mut tracker)?;
        assert!(matches!(out, Sent::Unconfirmed { .. }), "{out:?}");
        assert_eq!(state(&drafts), Some(State::Sending));
        // Never posted again from here.
        let again = send(&drafts, ID, answer, &mut tracker)?;
        assert!(matches!(again, Sent::Not(Verdict::Refuse(_))), "{again:?}");
        tracker.fails = None;
        tracker.holds = holds.map(str::to_owned);
        assert_eq!(settle(&drafts, ID, &mut tracker)?, want);
    }
    Ok(())
}

/// The real client's arguments, against a stand-in on disk.
#[test]
fn gh_is_asked_for_the_one_tracker_and_gets_the_shown_bytes() -> TestResult {
    let (dir, drafts) = store("gh", &record())?;
    let seen: PathBuf = dir.join("seen");
    std::fs::create_dir_all(&seen)?;
    let program = dir.join("gh");
    let script = format!(
        "#!/bin/sh\ncd '{}'\necho \"$*\" >> calls\ncase \"$2\" in\n  list) echo '[]';;\n  create) printf '%s' \"$8\" > title; cp \"${{10}}\" body; echo {AT};;\n  view) python3 -c 'import json; print(json.dumps({{\"title\": open(\"title\").read(), \"body\": open(\"body\").read()}}))';;\nesac\n",
        seen.display()
    );
    std::fs::write(&program, script)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
    let deny = no_list();
    let shown = prepare(&drafts, ID, &deny)?;
    let mut gh = crate::report::Gh { program };
    let answer = (Some(shown.digest.as_str()), Standing::Ask, &deny);
    let out = send(&drafts, ID, answer, &mut gh)?;
    assert_eq!(
        out,
        Sent::Posted {
            issue: AT.to_owned()
        }
    );
    assert_eq!(std::fs::read_to_string(seen.join("body"))?, shown.body);
    assert_eq!(std::fs::read_to_string(seen.join("title"))?, shown.title);
    let calls = std::fs::read_to_string(seen.join("calls"))?;
    let first = calls.lines().next().unwrap_or_default();
    assert_eq!(
        first,
        format!(
            "issue list --repo writfold-dev/writfold --state all --search {ID} in:body --json url"
        )
    );
    let mut missing = crate::report::Gh {
        program: dir.join("no-such-gh"),
    };
    assert_eq!(missing.find(ID), Err(Unreached::NoClient));
    Ok(())
}
