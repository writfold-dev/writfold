//! `kind=vocab` citations (#306): the verdict of a pinned reference to a
//! declaration of the vocabulary or a part of one. The facts are read
//! from the vocabulary as the working tree has it ([`Lookup`]); the
//! decision is `writfold_core::verdict::declared` (law U: `gone` needs the
//! whole directory). No Git is run and nothing is stored. Tested IO.
use super::{Checked, Cite, Verdict, unverifiable};
use crate::error::{KbError, Result};
use crate::vocab::cited::{Gone, Located, Lookup};
use crate::vocab::vref::{self, VRef};
use writfold_core::verdict::{self as kernel, Found, Pinned};
use writfold_sources::diag::suggest::did_you_mean;

/// `def=` is 16 hexadecimal digits.
pub fn is_def(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The verdict of one vocabulary citation at `head`.
pub fn check(lookup: &Lookup<'_>, cite: &Cite, head: &str) -> Checked {
    let (r, def) = match read(cite) {
        Ok(read) => read,
        Err(why) => return unverifiable(why),
    };
    let located = lookup.locate(&r, Some(&def));
    let verdict = judge(&r, &def, &located);
    Checked {
        verdict,
        head: head.to_owned(),
        recorded: None,
    }
}

/// The reference and the pin a token carries.
fn read(cite: &Cite) -> std::result::Result<(VRef, String), String> {
    let id = cite.field("id").ok_or_else(|| "missing id=".to_owned())?;
    let r = vref::parse(&id).ok_or_else(|| format!("id={id} is not a vocabulary reference"))?;
    let def = cite.field("def").ok_or_else(|| "missing def=".to_owned())?;
    match is_def(&def) {
        true => Ok((r, def.to_ascii_lowercase())),
        false => Err(format!("def={def} is not 16 hexadecimal digits")),
    }
}

fn judge(r: &VRef, cited: &str, located: &Located) -> Verdict {
    let (found, whole, pinned, elsewhere) = match located {
        Located::One { def, .. } => {
            let pinned = if def == cited {
                Pinned::Same
            } else {
                Pinned::Differs
            };
            (Found::One, true, pinned, false)
        }
        Located::Unread { .. } => (Found::One, false, Pinned::Unread, false),
        Located::Many(_) => (Found::Ambiguous, false, Pinned::Same, false),
        Located::Missing(g) => (Found::None, g.whole, Pinned::Same, g.elsewhere.is_some()),
    };
    match kernel::declared(found, whole, pinned, elsewhere) {
        kernel::Verdict::Fresh => Verdict::Fresh,
        kernel::Verdict::Changed => Verdict::Changed {
            detail: Some(format!("{r} def {cited} → {}", now(located))),
        },
        kernel::Verdict::Renamed => Verdict::Renamed {
            to: elsewhere_name(located),
        },
        kernel::Verdict::Gone => Verdict::Gone {
            detail: Some(gone(r, located)),
        },
        _ => Verdict::Unverifiable(why(r, located)),
    }
}

fn now(located: &Located) -> String {
    match located {
        Located::One { def, .. } => def.clone(),
        _ => String::new(),
    }
}

fn elsewhere_name(located: &Located) -> String {
    match located {
        Located::Missing(g) => g.elsewhere.clone().unwrap_or_default(),
        _ => String::new(),
    }
}

fn gone(r: &VRef, located: &Located) -> String {
    match located {
        Located::Missing(g) if g.has.is_some() => {
            let (what, _, named) = r.part_words();
            format!("{} has no {what} {named:?}", r.node())
        }
        _ => format!("{} is not declared", r.node()),
    }
}

/// Why nothing could be said.
fn why(r: &VRef, located: &Located) -> String {
    match located {
        Located::Many(names) => format!("{} names {}: {}", r.node(), names.len(), names.join(", ")),
        Located::Unread { name } => format!("the file declaring {name} does not read"),
        _ => format!(
            "a file of {} did not read, so {} may be in it",
            r.sort.dir(),
            r.node()
        ),
    }
}

/// `cite make --kind vocab id=<reference>`: the token that pins what the
/// reference names now. Refused when it names nothing, or when its
/// declaration cannot be read (nothing is then pinned).
pub fn make(lookup: &Lookup<'_>, fields: &[(String, String)], now: i64) -> Result<String> {
    let [(key, id)] = fields else {
        return Err(KbError::Usage(
            "cite make --kind vocab takes id=<reference> and nothing else".into(),
        ));
    };
    if key != "id" {
        return Err(KbError::Usage(format!(
            "{key}= does not apply: pass id=<reference>"
        )));
    }
    let r = vref::parse(id).ok_or_else(|| {
        KbError::Usage(format!(
            "{id:?} is not a vocabulary reference: write id={}",
            vref::FORM
        ))
    })?;
    match lookup.locate(&r, None) {
        Located::One { def, .. } => writfold_sources::citations::cite_token(&[
            ("kind", "vocab".to_owned()),
            ("id", r.to_string()),
            ("def", def),
            ("seen", writfold_sources::citations::seen(now)),
        ])
        .map_err(KbError::from),
        Located::Unread { name } => Err(KbError::Refused(format!(
            "the file declaring {name} does not read, so there is nothing to pin; next: writfold kb vocab check"
        ))),
        Located::Many(names) => Err(KbError::Refused(format!(
            "{} names {} declarations ({}); write the qualified name",
            r.node(),
            names.len(),
            names.join(", ")
        ))),
        Located::Missing(g) => Err(KbError::Refused(missing(&r, &g))),
    }
}

/// Why a reference that names nothing is refused.
pub fn missing(r: &VRef, g: &Gone) -> String {
    if let Some(has) = &g.has {
        let (what, plural, named) = r.part_words();
        return format!(
            "{} has no {what} {named:?}; its {plural} are: {}",
            r.node(),
            has.join(", ")
        );
    }
    let named = format!("{} {:?} is not declared", r.sort.word(), r.name);
    let near: Vec<String> = (g.near.iter())
        .map(|n| format!("{}:{n}", r.sort.word()))
        .collect();
    let near: Vec<&str> = near.iter().map(String::as_str).collect();
    match (g.whole, did_you_mean(&near, '`')) {
        (false, _) => format!(
            "{named} among the files that read, and a file of {} did not read",
            r.sort.dir()
        ),
        (true, Some(help)) => format!("{named}; {help}"),
        (true, None) => named,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocab::vref::parse;

    fn word(located: &Located) -> &'static str {
        match parse("kind:a") {
            Some(r) => judge(&r, "0123456789abcdef", located).name(),
            None => "unparsed",
        }
    }

    fn missing(whole: bool, elsewhere: Option<&str>) -> Located {
        Located::Missing(Gone {
            whole,
            near: Vec::new(),
            has: None,
            elsewhere: elsewhere.map(str::to_owned),
        })
    }

    #[test]
    fn each_word_is_the_kernels() {
        let one = |def: &str| Located::One {
            name: "a".into(),
            def: def.into(),
        };
        assert_eq!(word(&one("0123456789abcdef")), "fresh");
        assert_eq!(word(&one("ffffffffffffffff")), "changed");
        assert_eq!(word(&missing(true, None)), "gone");
        assert_eq!(word(&missing(true, Some("b"))), "renamed");
        // Never gone from a directory that was not read whole.
        assert_eq!(word(&missing(false, None)), "unverifiable");
        assert_eq!(word(&missing(false, Some("b"))), "unverifiable");
        // Two candidates are never chosen between; an unread file pins nothing.
        let two = Located::Many(vec!["a".into(), "a".into()]);
        assert_eq!(word(&two), "unverifiable");
        assert_eq!(word(&Located::Unread { name: "a".into() }), "unverifiable");
    }

    #[test]
    fn a_digest_is_sixteen_hex_digits() {
        assert!(is_def("0123456789abcdef") && is_def("0123456789ABCDEF"));
        assert!(!is_def("0123456789abcde") && !is_def("0123456789abcdeg"));
    }
}
