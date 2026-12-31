//! A line of the record: one response as it is written, or the responses of
//! a day and model folded into one. A count the provider did not report is
//! an absent key, so "not reported" and zero stay apart.
use serde_json::{Map, Value};
use writfold_harness::event::{Stated, Used};

/// The longest model name a line holds: the whole line stays far under
/// 4 KiB.
const MODEL: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds since 1970; of a folded line, its newest response.
    pub at: u64,
    /// The operator's date when it arrived.
    pub day: String,
    pub provider: String,
    /// `plan` or `key`.
    pub via: String,
    pub model: String,
    /// The responses of a folded line; none for one response.
    pub folded: Option<u64>,
    /// Of them, those with no usage report.
    pub unreported: u64,
    pub input: Option<u64>,
    pub cached: Option<u64>,
    pub written: Option<u64>,
    pub output: Option<u64>,
    /// The limits the response stated (#880), kept as they were written.
    pub stated: Option<Value>,
}

impl Line {
    #[cfg(test)]
    pub fn response(
        at: u64,
        day: String,
        via: &str,
        model: &str,
        used: Used,
        stated: Option<&Stated>,
    ) -> Self {
        Self::response_for(at, day, crate::auth::OPENAI.id, via, model, used, stated)
    }

    /// One response from `provider` (`openai`, `kimi`, `zai`, ...).
    pub fn response_for(
        at: u64,
        day: String,
        provider: &str,
        via: &str,
        model: &str,
        used: Used,
        stated: Option<&Stated>,
    ) -> Self {
        Line {
            at,
            day,
            provider: provider.to_owned(),
            via: via.to_owned(),
            model: model.chars().take(MODEL).collect(),
            folded: None,
            unreported: u64::from(used.input.is_none() && used.output.is_none()),
            input: used.input,
            cached: used.cached,
            written: used.written,
            output: used.output,
            stated: stated.map(crate::journal::stated::windows),
        }
    }

    /// The responses this line stands for.
    pub fn requests(&self) -> u64 {
        self.folded.unwrap_or(1)
    }

    pub fn written(&self) -> String {
        let mut keys = Map::new();
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                keys.insert(key.to_owned(), value);
            }
        };
        put("at", Some(self.at.into()));
        put("day", Some(self.day.clone().into()));
        put("provider", Some(self.provider.clone().into()));
        put("via", Some(self.via.clone().into()));
        put("model", Some(self.model.clone().into()));
        put("requests", self.folded.map(Value::from));
        let unreported = self.folded.map(|_| self.unreported);
        put("unreported", unreported.filter(|n| *n > 0).map(Value::from));
        put("in", self.input.map(Value::from));
        put("cached", self.cached.map(Value::from));
        put("written", self.written.map(Value::from));
        put("out", self.output.map(Value::from));
        put("stated", self.stated.clone());
        Value::Object(keys).to_string()
    }

    /// A line as it was written; nothing for one that was cut.
    pub fn read(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let word = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        let count = |key: &str| value.get(key).and_then(Value::as_u64);
        let (input, output) = (count("in"), count("out"));
        let folded = count("requests");
        let silent = u64::from(input.is_none() && output.is_none());
        Some(Line {
            at: count("at")?,
            day: word("day").filter(|day| day.len() == 10)?,
            provider: word("provider")?,
            via: word("via")?,
            model: word("model")?,
            folded,
            unreported: match folded {
                Some(_) => count("unreported").unwrap_or(0),
                None => silent,
            },
            input,
            cached: count("cached"),
            written: count("written"),
            output,
            stated: value.get("stated").cloned(),
        })
    }
}
