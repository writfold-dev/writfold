//! The bytes that would be posted. One function builds them, for `reports
//! show`, for the harness's box and for the send.
use super::record::Record;

/// The one tracker a report is for.
pub const TRACKER: &str = "writfold-dev/writfold";

/// The label of a report's issue.
pub const LABEL: &str = "agent-report";

/// The issue's title.
#[must_use]
pub fn title(r: &Record) -> String {
    format!("{}: {}", r.about, r.title)
}

/// The issue's body. `read` says whether a person read it before it was
/// posted. The reporter's own text stands in fenced blocks, so that nothing
/// in it mentions, links or renders.
#[must_use]
pub fn body(r: &Record, read: bool) -> String {
    let writfold = r.seen.last().map_or("", |s| s.writfold.as_str());
    let times = match r.seen.len() {
        1 => "1 time".to_owned(),
        n => format!("{n} times"),
    };
    let mut out = format!(
        "about: {}\nkind: {}\nversion: writfold {writfold} · {} · {} · {}\nfingerprint: {}\nseen: {times}\n",
        r.about,
        r.kind.word(),
        r.harness,
        r.model,
        r.platform,
        r.id
    );
    for (name, text) in [
        ("Expected", &r.expected),
        ("Got", &r.got),
        ("Repro", &r.repro),
    ] {
        if !text.is_empty() {
            let fence = fence(text);
            out.push_str(&format!("\n### {name}\n\n{fence}text\n{text}\n{fence}\n"));
        }
    }
    let replaced: Vec<String> = (r.replaced.iter())
        .map(|(what, n)| format!("{what} {n}"))
        .collect();
    let replaced = match replaced.is_empty() {
        true => "nothing".to_owned(),
        false => replaced.join(", "),
    };
    let by = match read {
        true => "A person read this report before it was posted.",
        false => "No person read this report before it was posted.",
    };
    out.push_str(&format!("\nReplaced before posting: {replaced}.\n\n{by}\n"));
    out
}

/// A fence longer than any run of backticks in `text`.
fn fence(text: &str) -> String {
    let longest = (text.split(|c| c != '`')).map(str::len).max().unwrap_or(0);
    "`".repeat(3.max(longest + 1))
}
