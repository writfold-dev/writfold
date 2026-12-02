//! The profile of `kb export` (#330) and its account (law U). Each
//! construct the export meets is a row: carried into RDFS and SHACL Core,
//! or set out by a named rule. An entry whose construct has no row, or
//! that could not be read or resolved, is left over. Whether the export
//! is whole is [`writfold_core::account::whole`] over the members (proved,
//! linked to `Calculus.whole`); listing and classing them is tested here.
use serde_json::{Value, json};
use writfold_core::account::{self, Member};

/// The profile's name, printed in the manifest.
pub const NAME: &str = "writfold-shacl-core/1";
/// The schema of the manifest document.
pub const SCHEMA: &str = "writfold-export/1";

/// How the profile takes a construct.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    Carried,
    /// Set out, by the rule named.
    SetOut(&'static str),
}

/// One row of the profile.
pub type Row = (&'static str, How);

/// The profile: every construct the export meets, and how it is taken.
pub const PROFILE: [Row; 16] = [
    ("kind", How::Carried),
    ("description", How::Carried),
    ("is_a", How::Carried),
    ("required", How::Carried),
    ("field", How::Carried),
    ("relation", How::Carried),
    ("ends", How::Carried),
    ("each_from", How::Carried),
    ("states", How::Carried),
    ("asset", How::Carried),
    ("relationship", How::Carried),
    ("changes", How::SetOut("lifecycle-changes")),
    ("needs", How::SetOut("gated-edges")),
    ("invariants", How::SetOut("invariants")),
    ("citations", How::SetOut("citations")),
    ("query", How::SetOut("query-surface")),
];

/// One thing the export met: an entity of the normal form or a record,
/// and the construct of it; `left` says why it could not be taken.
#[derive(Clone, Debug)]
pub struct Entry {
    pub entity: String,
    pub construct: &'static str,
    pub word: String,
    pub at: Option<(String, u32)>,
    pub left: Option<String>,
}

impl Entry {
    pub fn new(entity: &str, construct: &'static str, word: &str) -> Self {
        Entry {
            entity: entity.to_owned(),
            construct,
            word: word.to_owned(),
            at: None,
            left: None,
        }
    }

    pub fn at(mut self, path: &str, line: u32) -> Self {
        self.at = Some((path.to_owned(), line));
        self
    }

    pub fn left(mut self, why: impl Into<String>) -> Self {
        self.left = Some(why.into());
        self
    }
}

/// How the profile accounts for one entry, and why when it is left over.
pub fn class(profile: &[Row], e: &Entry) -> (Member, Option<&'static str>, Option<String>) {
    if let Some(why) = &e.left {
        return (Member::Remainder, None, Some(why.clone()));
    }
    match profile.iter().find(|(c, _)| *c == e.construct) {
        Some((_, How::Carried)) => (Member::Judged, None, None),
        Some((_, How::SetOut(rule))) => (Member::DeclaredOut, Some(rule), None),
        None => {
            let why = format!("the profile names no construct {:?}", e.construct);
            (Member::Remainder, None, Some(why))
        }
    }
}

/// The account of every entry.
pub struct Tally {
    pub carried: Vec<Value>,
    pub set_out: Vec<Value>,
    pub left: Vec<Value>,
    pub whole: bool,
}

fn shown(e: &Entry) -> Value {
    let mut out = json!({"entity": e.entity, "construct": e.construct, "word": e.word});
    if let Some((path, line)) = &e.at {
        out["at"] = json!({"path": path, "line": line});
    }
    out
}

/// Class every entry, sorted by entity, construct and word.
pub fn tally(profile: &[Row], entries: &mut [Entry]) -> Tally {
    entries
        .sort_by(|a, b| (&a.entity, a.construct, &a.word).cmp(&(&b.entity, b.construct, &b.word)));
    let mut members = Vec::with_capacity(entries.len());
    let mut t = Tally {
        carried: Vec::new(),
        set_out: Vec::new(),
        left: Vec::new(),
        whole: false,
    };
    for e in entries.iter() {
        let (member, rule, why) = class(profile, e);
        let mut value = shown(e);
        match member {
            Member::Judged => t.carried.push(value),
            Member::DeclaredOut => {
                value["rule"] = json!(rule);
                t.set_out.push(value);
            }
            Member::Remainder => {
                value["why"] = json!(why);
                t.left.push(value);
            }
        }
        members.push(member);
    }
    t.whole = account::whole(&members);
    t
}

/// What the profile sets out whatever the vocabulary holds.
pub fn standing() -> Vec<Entry> {
    vec![
        Entry::new(
            "profile",
            "citations",
            "kind=vocab citations and def digests",
        ),
        Entry::new("profile", "query", "find --where"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_with_no_row_is_left_over() {
        let mut entries = vec![
            Entry::new("kind:a", "kind", "a"),
            Entry::new("lifecycle:l", "invariants", "2"),
        ];
        assert!(tally(&PROFILE, &mut entries).whole);
        let fewer: Vec<Row> = PROFILE
            .into_iter()
            .filter(|(c, _)| *c != "invariants")
            .collect();
        let t = tally(&fewer, &mut entries);
        assert!(!t.whole);
        assert_eq!(t.left.len(), 1);
        assert_eq!(
            t.left[0]["why"],
            "the profile names no construct \"invariants\""
        );
    }

    #[test]
    fn a_left_entry_is_never_carried() {
        let mut entries = vec![Entry::new("asset:x", "asset", "x").left("did not read")];
        let t = tally(&PROFILE, &mut entries);
        assert!(!t.whole && t.carried.is_empty() && t.left.len() == 1);
    }
}
