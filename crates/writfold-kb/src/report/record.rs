//! `writfold-report/1`: one draft as it is kept.
use serde_json::{Value, json};
use writfold_core::native::report::State;

pub const SCHEMA: &str = "writfold-report/1";

/// What kind of fault.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// It did what its description does not allow.
    Bug,
    /// A refusal that contradicts itself or whose `next:` leads nowhere.
    Refusal,
    /// It worked and cost a detour.
    Friction,
    /// The description is wrong.
    Docs,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Bug, Kind::Refusal, Kind::Friction, Kind::Docs];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Refusal => "refusal",
            Self::Friction => "friction",
            Self::Docs => "docs",
        }
    }

    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.word() == word)
    }
}

/// Whose fault it is. Only a fault of Writfold's own is ever sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Builtin,
    Mcp,
    Project,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Builtin, Source::Mcp, Source::Project];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Mcp => "mcp",
            Self::Project => "project",
        }
    }

    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.word() == word)
    }
}

const STATES: [(State, &str); 6] = [
    (State::Draft, "draft"),
    (State::Sending, "sending"),
    (State::Opened, "opened"),
    (State::Sent, "sent"),
    (State::Known, "known"),
    (State::Dropped, "dropped"),
];

pub(super) fn state_word(state: State) -> &'static str {
    (STATES.iter())
        .find(|s| s.0 == state)
        .map_or("draft", |s| s.1)
}

/// One time the fault was met. It stays on this machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sighting {
    pub session: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    pub writfold: String,
}

/// One draft. Its text fields are redacted before it is made.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    /// The fingerprint.
    pub id: String,
    pub state: State,
    /// `agent`, or `host` for a draft the host made itself.
    pub by: String,
    pub about: String,
    pub source: Source,
    pub kind: Kind,
    pub title: String,
    pub expected: String,
    pub got: String,
    pub repro: String,
    pub harness: String,
    pub model: String,
    pub platform: String,
    pub seen: Vec<Sighting>,
    /// What redaction replaced, as kinds and counts.
    pub replaced: Vec<(String, usize)>,
    /// The issue that holds it, once sent or found on the tracker.
    pub issue: Option<String>,
}

impl Record {
    pub(super) fn to_json(&self) -> Value {
        let seen: Vec<Value> = (self.seen.iter())
            .map(|s| json!({"session": s.session, "at": s.at, "writfold": s.writfold}))
            .collect();
        let replaced: Vec<Value> = (self.replaced.iter())
            .map(|(what, count)| json!({"what": what, "count": count}))
            .collect();
        json!({"schema": SCHEMA, "id": self.id, "state": state_word(self.state), "by": self.by,
               "about": self.about, "source": self.source.word(), "kind": self.kind.word(),
               "title": self.title, "expected": self.expected, "got": self.got,
               "repro": self.repro, "harness": self.harness, "model": self.model,
               "platform": self.platform, "seen": seen, "replaced": replaced,
               "issue": self.issue})
    }

    pub(super) fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        (text("schema")? == SCHEMA).then_some(())?;
        let state = text("state")?;
        let seen = value.get("seen")?.as_array()?.iter().map(|s| {
            let text = |key: &str| s.get(key)?.as_str().map(str::to_owned);
            Some(Sighting {
                session: text("session"),
                at: text("at")?,
                writfold: text("writfold")?,
            })
        });
        let replaced = value.get("replaced")?.as_array()?.iter().map(|r| {
            let count = usize::try_from(r.get("count")?.as_u64()?).ok()?;
            Some((r.get("what")?.as_str()?.to_owned(), count))
        });
        Some(Record {
            id: text("id")?,
            state: STATES.iter().find(|s| s.1 == state)?.0,
            by: text("by")?,
            about: text("about")?,
            source: Source::of(&text("source")?)?,
            kind: Kind::of(&text("kind")?)?,
            title: text("title")?,
            expected: text("expected")?,
            got: text("got")?,
            repro: text("repro")?,
            harness: text("harness")?,
            model: text("model")?,
            platform: text("platform")?,
            seen: seen.collect::<Option<_>>()?,
            replaced: replaced.collect::<Option<_>>()?,
            issue: text("issue"),
        })
    }
}
