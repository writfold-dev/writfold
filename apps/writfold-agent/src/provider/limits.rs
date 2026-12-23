//! One place where a provider's statement about its limits is read, one row
//! per provider and sign-in (#880). A reader is a parser of what arrived
//! with a response: it asks nothing of anyone, and a part that was not
//! stated, or cannot be read, is absent.
use serde_json::Value;
use writfold_harness::event::{Resets, Window};

/// The response headers a reader may read: names in lower case.
pub type Head = Vec<(String, String)>;

/// The headers kept of a response. No other header leaves the transport.
pub const KEPT: &str = "x-ratelimit-";

/// How one provider and sign-in states its limits.
pub struct Reader {
    pub id: &'static str,
    #[cfg_attr(not(test), expect(dead_code, reason = "only a test reads it yet"))]
    pub says: &'static str,
    pub page: Option<&'static str>,
    /// The response's headers and its last stream event in, windows out.
    pub read: fn(&Head, Option<&Value>) -> Vec<Window>,
}

const OPENAI_KEY: Reader = Reader {
    id: "openai-key",
    says: "OpenAI, with an API key",
    page: Some("https://platform.openai.com/settings/organization/limits"),
    read: api_key,
};

/// The route a ChatGPT plan uses states no limit that is known (#879), so
/// this reads nothing.
const OPENAI_PLAN: Reader = Reader {
    id: "openai-plan",
    says: "OpenAI, with a ChatGPT plan",
    page: Some(crate::auth::USAGE),
    read: |_, _| Vec::new(),
};

pub const READERS: &[Reader] = &[OPENAI_KEY, OPENAI_PLAN];

/// The reader of a route: `plan` or `key`.
pub fn reader(plan: bool) -> Option<&'static Reader> {
    let id = if plan { "openai-plan" } else { "openai-key" };
    READERS.iter().find(|reader| reader.id == id)
}

/// Where OpenAI shows an API key's limits.
pub fn key_page() -> Option<&'static str> {
    reader(false)?.page
}

/// The `x-ratelimit-*` headers OpenAI documents for an API key.
fn api_key(head: &Head, _: Option<&Value>) -> Vec<Window> {
    let said = |name: String| {
        (head.iter())
            .find(|(one, _)| *one == name)
            .map(|(_, value)| value.as_str())
    };
    ["requests", "tokens"]
        .into_iter()
        .filter_map(|what| {
            let count = |part: &str| number(said(format!("{KEPT}{part}-{what}"))?);
            let left = count("remaining").zip(count("limit"));
            let resets = said(format!("{KEPT}reset-{what}"))
                .and_then(|text| Some(Resets::After(seconds(text)?, text.to_owned())));
            (left.is_some() || resets.is_some()).then(|| Window {
                name: what.to_owned(),
                left,
                resets,
                ..Window::default()
            })
        })
        .collect()
}

/// Digits and nothing else.
fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok())?
}

/// A length such as `1s`, `6m0s`, `120ms` or `1h2m3.5s`, in whole seconds,
/// a part of a second counting as one.
fn seconds(text: &str) -> Option<u64> {
    let mut rest = text;
    let mut millis: u64 = 0;
    loop {
        let at = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let (count, after) = rest.split_at(at);
        let (unit, size) = [("ms", 1), ("h", 3_600_000), ("m", 60_000), ("s", 1_000)]
            .into_iter()
            .find(|(unit, _)| after.starts_with(unit))?;
        millis = millis.checked_add(thousandths(count)?.checked_mul(size)?.div_ceil(1_000))?;
        rest = after.strip_prefix(unit)?;
        if rest.is_empty() {
            return Some(millis.div_ceil(1_000));
        }
    }
}

/// `7`, `7.6` or `7.66` in thousandths; finer parts round up.
fn thousandths(count: &str) -> Option<u64> {
    let (whole, part) = count.split_once('.').unwrap_or((count, "0"));
    let first: String = part.chars().chain("000".chars()).take(3).collect();
    let finer = u64::from(part.chars().skip(3).any(|c| c != '0'));
    number(whole)?
        .checked_mul(1_000)?
        .checked_add(number(&first)?)?
        .checked_add(number(part).map(|_| finer)?)
}
