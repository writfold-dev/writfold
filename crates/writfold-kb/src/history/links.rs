//! The tracker vocabulary (#31): which trailer keys count and what a
//! reference looks like, in `.writfold/links.toml` of the KB root.
//!
//! ```text
//! schema = "writfold-links/1"
//! trailers = ["Refs", "Closes"]      # counted keys, matched without case
//! forms = ['#[0-9]+', '[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+', '[A-Z][A-Z0-9]*-[0-9]+']
//! ```
//!
//! Without the file, the defaults above. Each form is a regular expression
//! a whole reference must match. Reading and checking are tested, not
//! proved.
use crate::defs::Check;
use crate::defs::fields::Field;
use crate::gate::def_check::schema;
use regex::Regex;
use std::path::Path;
use writfold_core::diag::Report;

pub const PATH: &str = ".writfold/links.toml";
pub const SCHEMA: &str = "writfold-links/1";
const KEYS: [&str; 3] = ["schema", "trailers", "forms"];
const TRAILERS: [&str; 2] = ["Refs", "Closes"];
const FORMS: [&str; 3] = [
    "#[0-9]+",
    "[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+",
    "[A-Z][A-Z0-9]*-[0-9]+",
];

/// The counted trailer keys and the reference forms.
#[derive(Clone, Debug)]
pub struct Links {
    pub trailers: Vec<String>,
    pub forms: Vec<Regex>,
}

/// A form anchored to the whole reference; `None` when it is not a
/// regular expression.
fn anchored(form: &str) -> Option<Regex> {
    Regex::new(&format!("^(?:{form})$")).ok()
}

impl Links {
    /// The default vocabulary.
    pub fn defaults() -> Self {
        Self {
            trailers: TRAILERS.iter().map(|k| (*k).to_owned()).collect(),
            forms: FORMS.iter().filter_map(|f| anchored(f)).collect(),
        }
    }

    /// Whether `key` is a counted trailer key.
    pub fn counts(&self, key: &str) -> bool {
        self.trailers.iter().any(|k| k.eq_ignore_ascii_case(key))
    }

    /// Whether `text` is a whole reference in one of the forms.
    pub fn is_reference(&self, text: &str) -> bool {
        self.forms.iter().any(|f| f.is_match(text))
    }
}

/// The vocabulary of the KB at `root`: the file's, or the defaults when
/// there is none; `Err` with a one-line reason when it cannot be read.
pub fn read(root: &Path) -> Result<Links, String> {
    let text = match std::fs::read_to_string(root.join(PATH)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Links::defaults()),
        Err(e) => return Err(format!("{PATH}: {e}")),
    };
    check(&text, PATH).map_err(|report| crate::defs::why(&report))
}

fn words(c: &mut Check<'_>, key: &str, forms: bool) -> Option<Option<Vec<String>>> {
    let list = match c.list(key) {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    let mut ok = true;
    for item in &list.value {
        let text = item.str();
        let bad = match forms {
            true => anchored(text).is_none(),
            false => {
                text.is_empty() || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }
        };
        if bad {
            let why = match forms {
                true => format!("form {text:?} is not a regular expression"),
                false => format!("trailer key {text:?} must be letters, digits and -"),
            };
            c.error("value.form", Some(item.span), why)
                .label("not usable here");
            ok = false;
        }
    }
    if list.value.is_empty() {
        let why = format!("`{key}` is empty: no trailer would ever count");
        c.error("value.form", Some(list.span), why).label("empty");
        ok = false;
    }
    ok.then(|| Some(list.value.into_iter().map(|t| t.value.text).collect()))
}

/// Check the file's text, shown as `shown`.
pub fn check(text: &str, shown: &str) -> Result<Links, Report> {
    let mut c = Check::read(shown, text, "a tracker vocabulary");
    c.unknown_keys(&KEYS, &KEYS, "not a links key");
    schema(&mut c, SCHEMA);
    let trailers = words(&mut c, "trailers", false);
    let forms = words(&mut c, "forms", true);
    let found = match (trailers, forms) {
        (Some(trailers), Some(forms)) => {
            let mut links = Links::defaults();
            if let Some(trailers) = trailers {
                links.trailers = trailers;
            }
            if let Some(forms) = forms {
                links.forms = forms.iter().filter_map(|f| anchored(f)).collect();
            }
            Some(links)
        }
        _ => None,
    };
    c.finish(found)
}

#[cfg(test)]
mod tests {
    use super::{Links, check};

    #[test]
    fn defaults_and_a_declared_vocabulary() -> Result<(), Box<dyn std::error::Error>> {
        let d = Links::defaults();
        assert!(d.counts("refs") && d.counts("Closes") && !d.counts("Fixes"));
        for good in ["#31", "writfold-dev/writfold#31", "ABC-123"] {
            assert!(d.is_reference(good), "{good}");
        }
        for bad in ["31", "#", "abc-12", "x#31y", "see"] {
            assert!(!d.is_reference(bad), "{bad}");
        }
        let text = "schema = \"writfold-links/1\"\ntrailers = [\"Fixes\"]\nforms = ['T[0-9]+']\n";
        let l = check(text, "links.toml").map_err(|r| crate::defs::why(&r))?;
        assert!(l.counts("fixes") && !l.counts("Refs"));
        assert!(l.is_reference("T7") && !l.is_reference("#7") && !l.is_reference("xT7"));
        Ok(())
    }

    #[test]
    fn faults_are_reported() {
        for text in [
            "schema = \"writfold-links/1\"\nforms = ['(']\n",
            "schema = \"writfold-links/1\"\ntrailers = [\"a b\"]\n",
            "schema = \"writfold-links/1\"\ntrailers = []\n",
            "schema = \"writfold-links/2\"\n",
            "schema = \"writfold-links/1\"\npatterns = []\n",
        ] {
            assert!(check(text, "links.toml").is_err(), "{text}");
        }
    }
}
