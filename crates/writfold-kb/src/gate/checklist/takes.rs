//! Who may answer a checklist's items, and a default of own evidence
//! (law P, RFC 2026-11-29-evidence-provenance, #232):
//!
//! ```toml
//! takes = ["check", "report"]   # the issuers whose references can answer an item
//! evidence = "own"              # every item that names no evidence needs its own
//! ```
//!
//! `takes` names one or more of `check`, `citation`, `report`, `look` and
//! `statement`, each once; absent, all five. It narrows `supported` rows
//! only: a `none-found` row cites looks by definition, and `kb lint` warns
//! about a checklist that takes no `look` but lists items in `none_found`
//! (`value.conflict` (a warning), in `defs/lint_policy.rs`). `evidence = "own"` makes every item that
//! is not in `own_evidence` and has no `evidence_from` entry need evidence
//! made for it ([`writfold_core::bind::need`]). Each key joins the
//! definition's canonical lines only when written, so a checklist without
//! them keeps its digest. Reading is tested; the decisions are
//! [`writfold_core::bind::takes`] and [`writfold_core::bind::answered_under`].
use crate::defs::{Check, Field};
use writfold_core::bind::{Issuer, Takes};

/// The keys this module reads.
pub const KEYS: [&str; 2] = ["takes", "evidence"];
/// The issuer words, in canonical order.
pub const ISSUERS: [&str; 5] = ["check", "citation", "report", "look", "statement"];

/// Every issuer: a checklist without `takes`.
pub const ALL: Takes = Takes {
    check: true,
    citation: true,
    report: true,
    look: true,
    statement: true,
};

/// The word for an issuer.
pub fn word(i: Issuer) -> &'static str {
    match i {
        Issuer::Check => "check",
        Issuer::Citation => "citation",
        Issuer::Report => "report",
        Issuer::Look => "look",
        Issuer::Statement => "statement",
    }
}

fn parse(w: &str) -> Option<Issuer> {
    match w {
        "check" => Some(Issuer::Check),
        "citation" => Some(Issuer::Citation),
        "report" => Some(Issuer::Report),
        "look" => Some(Issuer::Look),
        "statement" => Some(Issuer::Statement),
        _ => None,
    }
}

/// `takes` and `evidence` as written.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Provenance {
    /// The issuers named, in canonical order; `None` when absent.
    pub takes: Option<Vec<Issuer>>,
    /// `evidence = "own"`.
    pub own: bool,
}

impl Provenance {
    /// The issuers taken, as the kernel reads them.
    pub fn allowed(&self) -> Takes {
        match &self.takes {
            None => ALL,
            Some(list) => Takes {
                check: list.contains(&Issuer::Check),
                citation: list.contains(&Issuer::Citation),
                report: list.contains(&Issuer::Report),
                look: list.contains(&Issuer::Look),
                statement: list.contains(&Issuer::Statement),
            },
        }
    }

    /// The canonical lines, only for the keys written.
    pub fn canonical(&self) -> String {
        let mut out = String::new();
        if let Some(list) = &self.takes {
            let words: Vec<&str> = list.iter().map(|i| word(*i)).collect();
            let json = serde_json::to_string(&words).unwrap_or_default();
            out.push_str(&format!("takes={json}\n"));
        }
        if self.own {
            out.push_str("evidence=\"own\"\n");
        }
        out
    }
}

/// Words joined for a sentence: `a check or a report`.
pub fn phrase(list: &[Issuer]) -> String {
    let words: Vec<String> = list.iter().map(|i| format!("a {}", word(*i))).collect();
    match words.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

/// Read `takes`: `Some(None)` when absent.
fn takes(c: &mut Check<'_>) -> Option<Option<Vec<Issuer>>> {
    let list = match c.list("takes") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(l) => l,
    };
    let mut ok = true;
    let mut found: Vec<Issuer> = Vec::new();
    if list.value.is_empty() {
        let why = "`takes` names at least one issuer".to_owned();
        c.error("value.form", Some(list.span), why).label("empty");
        return None;
    }
    for entry in &list.value {
        match parse(entry.str()) {
            Some(i) if found.contains(&i) => {
                let why = format!("`takes` names {} twice", entry.str());
                c.error("value.twice", Some(entry.span), why)
                    .label("named again");
                ok = false;
            }
            Some(i) => found.push(i),
            None => {
                let why = format!("unknown issuer {:?}", entry.str());
                c.unknown_value(entry.span, why, "not an issuer", entry.str(), &ISSUERS, '"');
                ok = false;
            }
        }
    }
    found.sort_by_key(|i| ISSUERS.iter().position(|w| *w == word(*i)));
    ok.then_some(Some(found))
}

/// Read `evidence`: `own`, or absent.
fn own(c: &mut Check<'_>) -> Option<bool> {
    match c.text("evidence") {
        Field::Absent => Some(false),
        Field::Bad => None,
        Field::Got(t) if t.str() == "own" => Some(true),
        Field::Got(t) => {
            let why = format!("`evidence` is \"own\", not {:?}", t.str());
            c.unknown_value(
                t.span,
                why,
                "not an evidence default",
                t.str(),
                &["own"],
                '"',
            );
            None
        }
    }
}

/// Read both keys.
pub fn check(c: &mut Check<'_>) -> Option<Provenance> {
    let (takes, own) = (takes(c), own(c));
    Some(Provenance {
        takes: takes?,
        own: own?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_and_allowed() {
        assert_eq!(phrase(&[Issuer::Check]), "a check");
        assert_eq!(
            phrase(&[Issuer::Check, Issuer::Report]),
            "a check or a report"
        );
        assert_eq!(
            phrase(&[Issuer::Check, Issuer::Citation, Issuer::Report]),
            "a check, a citation or a report"
        );
        let p = Provenance {
            takes: Some(vec![Issuer::Check]),
            own: true,
        };
        assert!(p.allowed().check && !p.allowed().look);
        assert_eq!(p.canonical(), "takes=[\"check\"]\nevidence=\"own\"\n");
        assert_eq!(Provenance::default().canonical(), "");
        assert_eq!(Provenance::default().allowed(), ALL);
    }
}
