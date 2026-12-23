//! A draft the host makes itself (#891), for a fault it sees without a
//! model. It holds no text of the project by its type: a declared name, a
//! class, and a place in Writfold's own source. There is nowhere to put a
//! message, an argument or a path of the work tree.
use super::fingerprint;
use super::keep::{Kept, drafts_of};
use super::record::{Kind, Record, Sighting, Source};
use super::{about, settings};
use crate::error::Result;
use crate::time;
use std::path::Path;
use writfold_core::native::report::State;

/// What kind of fault the host saw.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Panic,
    JournalWrite,
}

impl Class {
    fn words(self) -> &'static str {
        match self {
            Self::Panic => "a panic",
            Self::JournalWrite => "a failed journal write",
        }
    }
}

/// One fault of Writfold, as far as a draft may say it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fault {
    about: String,
    class: Class,
    file: String,
    line: u32,
}

impl Fault {
    /// `file` is a source file as the compiler names Writfold's own
    /// (`crates/…` or `apps/…`); any other path is not Writfold's to report,
    /// and gives no fault. An `about` Writfold does not declare reads
    /// `harness`.
    #[must_use]
    pub fn new(about: &str, class: Class, file: &str, line: u32) -> Option<Fault> {
        let own = (file.starts_with("crates/") || file.starts_with("apps/"))
            && file.ends_with(".rs")
            && !file.contains("..")
            && file
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c));
        let about = match about::declared(about) {
            true => about,
            false => "harness",
        };
        own.then(|| Fault {
            about: about.to_owned(),
            class,
            file: file.to_owned(),
            line,
        })
    }
}

/// Stores the draft of a fault, or counts a sighting of its draft. It does
/// not count in a session's five. It never waits for another writer: a held
/// lock is no draft.
pub fn keep_fault(kb: &Path, cwd: &Path, fault: &Fault, session: &str, now: i64) -> Result<Kept> {
    let ws = crate::workspace::discover(Some(kb), cwd)?;
    settings::drafting_allowed(&ws.root)?;
    let drafts = drafts_of(&ws)?;
    let got = format!("{} at {}:{}", fault.class.words(), fault.file, fault.line);
    let id = fingerprint(&fault.about, Kind::Bug.word(), &got);
    let seen = Sighting {
        session: Some(session.to_owned()),
        at: time::stamp(now),
        writfold: env!("CARGO_PKG_VERSION").to_owned(),
    };
    let _held = drafts.lock_at_once()?;
    if let Some(mut old) = drafts.load(&id)? {
        old.seen.push(seen);
        drafts.save(&old)?;
        return Ok(Kept {
            record: old,
            fresh: false,
        });
    }
    let record = Record {
        id,
        state: State::Draft,
        by: "host".to_owned(),
        about: fault.about.clone(),
        source: Source::Builtin,
        kind: Kind::Bug,
        title: format!("internal fault: {got}"),
        expected: "no internal fault".to_owned(),
        got,
        repro: String::new(),
        harness: "writfold-agent".to_owned(),
        model: "none".to_owned(),
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        seen: vec![seen],
        replaced: Vec::new(),
        issue: None,
    };
    drafts.save(&record)?;
    Ok(Kept {
        record,
        fresh: true,
    })
}
