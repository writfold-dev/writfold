//! A run policy (#245, RFC 2026-11-29-run-records): `.writfold/runs.toml`
//! may say `close_requires = [...]`, with `gates.met`, `gate:<id>`,
//! `step.met` and `step.settled` meaning what they mean in a guard rule.
//! Requirements that read differently on another clone (`run.current`,
//! `saw:`, `kb.published`) are refused: a close must read the same on
//! every clone. Reading the file is tested IO; whether a close is clean,
//! on the record or refused is the proved `passage::pass` (law L).
use crate::gate::toml::{Value, parse};
use crate::guard::rules::Require;
use std::path::Path;

/// The file, relative to the KB root.
pub const FILE: &str = ".writfold/runs.toml";
pub const SCHEMA: &str = "writfold-run-policy/1";

/// A run policy as read.
#[derive(Clone, Debug)]
pub struct RunPolicy {
    pub close_requires: Vec<Require>,
    /// The line of `close_requires`, for `@.writfold/runs.toml:N`.
    pub line: usize,
}

/// The requirements a close may ask for.
fn allowed(r: &Require) -> bool {
    matches!(
        r,
        Require::GatesMet | Require::Gate(_) | Require::StepMet | Require::StepSettled
    )
}

/// Parse a run policy's text.
pub fn parse_policy(text: &str) -> Result<RunPolicy, String> {
    let map = parse(text)?;
    match map.get("schema") {
        Some(Value::Str(s)) if s == SCHEMA => {}
        _ => return Err(format!("schema must be \"{SCHEMA}\"")),
    }
    if let Some(key) = map
        .keys()
        .find(|k| !matches!(k.as_str(), "schema" | "close_requires"))
    {
        return Err(format!("unknown key `{key}`"));
    }
    let words = match map.get("close_requires") {
        Some(Value::List(words)) => words.clone(),
        None => Vec::new(),
        _ => return Err("`close_requires` must be a list of requirements".into()),
    };
    let mut close_requires = Vec::new();
    for word in &words {
        match Require::parse(word) {
            Some(r) if allowed(&r) => close_requires.push(r),
            Some(_) => {
                return Err(format!(
                    "close_requires cannot take {word}: a close must read the same on every clone (gates.met, gate:<id>, step.met or step.settled)"
                ));
            }
            None => return Err(format!("close_requires: unknown requirement {word}")),
        }
    }
    let line = text
        .lines()
        .position(|l| l.trim_start().starts_with("close_requires"))
        .map_or(1, |i| i + 1);
    Ok(RunPolicy {
        close_requires,
        line,
    })
}

/// The KB's run policy: `Ok(None)` without the file.
pub fn read(root: &Path) -> Result<Option<RunPolicy>, String> {
    let path = root.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_policy(&text)
            .map(Some)
            .map_err(|e| format!("{FILE}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{FILE} cannot be read ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_policy;

    #[test]
    fn a_close_reads_the_same_on_every_clone() {
        let ok = parse_policy(
            "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gates.met\", \"gate:unit\"]\n",
        );
        assert_eq!(
            ok.map(|p| (p.close_requires.len(), p.line)).ok(),
            Some((2, 2))
        );
        for word in [
            "run.current",
            "kb.published",
            "plan.fresh",
            "saw:shell:git push",
        ] {
            let text =
                format!("schema = \"writfold-run-policy/1\"\nclose_requires = [\"{word}\"]\n");
            assert!(parse_policy(&text).is_err(), "{word}");
        }
        assert!(parse_policy("schema = \"writfold-run-policy/1\"\nclose = []\n").is_err());
        assert!(parse_policy("schema = \"writfold-run/1\"\n").is_err());
    }
}
