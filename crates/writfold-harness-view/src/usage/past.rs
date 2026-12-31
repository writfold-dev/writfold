//! What the screen is told of the record of use (#884): sums the host read
//! from it, and why there are none. A day is a count of days since
//! 1 January 1970, in the operator's own calendar.
use std::collections::BTreeMap;
use writfold_harness::event::Stated;

/// A day's counts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Day {
    /// Tokens in and out that the provider reported.
    pub tokens: u64,
    pub requests: u64,
}

/// A model's counts over the whole record.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ByModel {
    /// Provider id (e.g. from the usage record); empty when single-provider/legacy.
    pub provider: String,
    pub name: String,
    pub requests: u64,
    /// The days it was used.
    pub days: u64,
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

impl ByModel {
    pub fn tokens(&self) -> u64 {
        self.input.saturating_add(self.output)
    }

    /// Provider prefix from `provider` or the part before `/` in `name`.
    pub fn provider_key(&self) -> &str {
        if !self.provider.is_empty() {
            return &self.provider;
        }
        self.name.split_once('/').map_or("", |(p, _)| p)
    }

    /// Full `provider/id` name when a provider is known.
    pub fn full_name(&self) -> String {
        if self.provider.is_empty() || self.name.starts_with(&format!("{}/", self.provider)) {
            self.name.clone()
        } else {
            format!("{}/{}", self.provider, self.name)
        }
    }
}

/// The record as it was read.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Past {
    pub today: i64,
    /// The days of the last 52 weeks that have a response.
    pub days: BTreeMap<i64, Day>,
    /// The first day recorded; none while nothing is.
    pub first: Option<i64>,
    pub models: Vec<ByModel>,
    /// The requests whose usage the provider did not report.
    pub unreported: u64,
    /// The lines that were cut and could not be read.
    pub torn: u64,
    /// Where it is kept, as the operator would type it.
    pub kept: String,
    /// The newest limits stated, by sign-in: `plan` or `key`.
    pub stated: BTreeMap<String, Stated>,
    /// Today's request counts per provider (`(provider_name, requests)`).
    pub today_providers: Vec<(String, u64)>,
}

/// The record, as far as the host has it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Record {
    /// Being read.
    Reading,
    /// A harness file says `[usage] record = false`.
    Off,
    /// It cannot be read or kept, and why.
    Unreadable(String),
    Read(Past),
}

// Written out: the quality gate reads no `#[default]` attribute.
impl Record {
    const UNREAD: Record = Record::Reading;
}

impl Default for Record {
    fn default() -> Self {
        Record::UNREAD
    }
}

/// How a day's level is drawn: by what the terminal can show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cells {
    /// A square of two sizes in four tones.
    Tones,
    /// A bar of four heights: sixteen colours, or none.
    Bars,
    /// A digit: no UTF-8.
    Digits,
}

impl Cells {
    const RICHEST: Cells = Cells::Tones;
}

impl Default for Cells {
    fn default() -> Self {
        Cells::RICHEST
    }
}

/// The sentence a section of the record shows when there is nothing of it
/// to draw.
pub(super) fn nothing(record: &Record) -> Option<String> {
    let said = match record {
        Record::Reading => "reading the record…",
        Record::Off => "The record is off ([usage] record = false), so none of it is drawn.",
        Record::Unreadable(why) => {
            let why = crate::decide::escape(why);
            return Some(format!("The record cannot be read: {why}"));
        }
        Record::Read(past) if past.first.is_none() => {
            "Nothing is recorded yet; the first response starts the record."
        }
        Record::Read(_) => return None,
    };
    Some(said.to_owned())
}
