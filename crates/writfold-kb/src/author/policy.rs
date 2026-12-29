//! Project policy keys for Law W (#1847, RFC `docs/rfcs/2026-12-26-who-said-it.md`):
//! - `attested_from` and `waived_from` on gate definitions (`.writfold/gates/<id>.toml`)
//! - `skipped_from` on required steps (`.writfold/plans/required.toml`)
//! - `accepted_from`, `reopened_from`, `settled_from` on `.writfold/kb.toml`
use crate::defs::{Check, Field};
use std::path::Path;
use writfold_core::author::{Policy, Takes};

/// Every author word accepted in `*_from` policy lists.
pub const AUTHORS: [&str; 3] = ["operator", "model", "unwitnessed"];

/// Convert a validated author list into the core kernel's [`Takes`].
pub fn takes_from_list(words: &[String]) -> Takes {
    let has = |w: &str| words.iter().any(|x| x == w);
    Takes {
        operator: has("operator"),
        model: has("model"),
        unwitnessed: has("unwitnessed"),
    }
}

/// Canonical order of `*_from` words for digests and display.
pub fn canonical(words: &[String]) -> Vec<String> {
    AUTHORS
        .iter()
        .filter(|a| words.iter().any(|w| w == *a))
        .map(|a| (*a).to_owned())
        .collect()
}

/// Validate one author list key (`waived_from`, `attested_from`, `skipped_from`, ...).
/// Returns `Some(None)` when absent, `None` when invalid (faults reported to `c`).
pub fn check_list(c: &mut Check<'_>, key: &str) -> Option<Option<Vec<String>>> {
    let list = match c.list(key) {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(l) => l,
    };
    let mut ok = true;
    let mut words = Vec::new();
    for (n, w) in list.value.iter().enumerate() {
        if list.value[..n].iter().any(|x| x.str() == w.str()) {
            let why = format!("`{key}` names {} twice", w.str());
            c.error("value.twice", Some(w.span), why)
                .label("named again");
            ok = false;
        } else if !AUTHORS.contains(&w.str()) {
            let why = format!("unknown author {:?}", w.str());
            c.unknown_value(w.span, why, "not an author", w.str(), &AUTHORS, '"');
            ok = false;
        } else {
            words.push(w.value.text.clone());
        }
    }
    ok.then(|| Some(canonical(&words)))
}

/// Validate a string list parsed from `.writfold/kb.toml`.
pub fn validate_words(key: &str, raw: &[String]) -> std::result::Result<Vec<String>, String> {
    for (i, word) in raw.iter().enumerate() {
        if !AUTHORS.contains(&word.as_str()) {
            return Err(format!(
                "{key} lists unknown author {word:?} (expected operator, model, or unwitnessed)"
            ));
        }
        if raw[..i].iter().any(|prev| prev == word) {
            return Err(format!("{key} names {word:?} twice"));
        }
    }
    Ok(canonical(raw))
}

/// Build a [`Policy`] starting from [`super::default_policy`] and applying any
/// configured per-class author lists.
pub fn build(
    meets: Option<&[String]>,
    sets_aside: Option<&[String]>,
    reopens: Option<&[String]>,
    decides: Option<&[String]>,
    settles: Option<&[String]>,
) -> Policy {
    let mut p = super::default_policy();
    if let Some(w) = meets {
        p.meets = takes_from_list(w);
    }
    if let Some(w) = sets_aside {
        p.sets_aside = takes_from_list(w);
    }
    if let Some(w) = reopens {
        p.reopens = takes_from_list(w);
    }
    if let Some(w) = decides {
        p.decides = takes_from_list(w);
    }
    if let Some(w) = settles {
        p.settles = takes_from_list(w);
    }
    p
}

/// Read the KB-level [`Policy`] from `.writfold/kb.toml` (`accepted_from`,
/// `reopened_from`, `settled_from`), falling back to defaults when absent.
pub fn kb_policy(kb_root: &Path) -> Policy {
    match crate::write::commit::config_at(kb_root) {
        Some(cfg) => build(
            None,
            None,
            cfg.reopened_from.as_deref(),
            cfg.accepted_from.as_deref(),
            cfg.settled_from.as_deref(),
        ),
        None => super::default_policy(),
    }
}

/// Whether a configured `*_from` list opens the act beyond the operator alone.
pub fn opens_beyond_operator(words: &[String]) -> bool {
    words.iter().any(|w| w == "model" || w == "unwitnessed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_list_validates_and_canonicalizes() {
        let mut c = Check::read(
            "g.toml",
            "waived_from = [\"unwitnessed\", \"operator\"]\n",
            "g",
        );
        let got = check_list(&mut c, "waived_from");
        let parsed = c.finish(got);
        assert_eq!(
            parsed.ok().flatten(),
            Some(vec!["operator".into(), "unwitnessed".into()])
        );
    }

    #[test]
    fn check_list_refuses_unknown_and_duplicate() {
        let mut c = Check::read("g.toml", "waived_from = [\"bot\"]\n", "g");
        let got = check_list(&mut c, "waived_from");
        assert!(c.finish(got).is_err());

        let mut c = Check::read(
            "g.toml",
            "waived_from = [\"operator\", \"operator\"]\n",
            "g",
        );
        let got = check_list(&mut c, "waived_from");
        assert!(c.finish(got).is_err());
    }
}
