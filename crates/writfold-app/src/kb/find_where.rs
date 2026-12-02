//! `find --where EXPR [--expect none|some]` (#311, #317): an expression and
//! nothing else, and the expectation a guardrail judges the scan by.
use super::args::Common;
use writfold_kb::Verb;

/// `find --where EXPR`: an expression and nothing else (#311).
pub(super) fn find_where(
    common: &Common,
    positional: &[String],
    expr: &str,
) -> Result<Verb, String> {
    let others = common.signatures
        || !common.kinds.is_empty()
        || common.project.is_some()
        || common.limit.is_some()
        || common.values.contains_key("context")
        || common.switches.iter().any(|s| s == "each");
    if others || !positional.is_empty() {
        return Err(
            "find --where takes an expression and no text; narrow it with more clauses".into(),
        );
    }
    let want = match common.values.get("expect").map(String::as_str) {
        None => None,
        Some("none") => Some(writfold_kb::Expect::None),
        Some("some") => Some(writfold_kb::Expect::Some),
        Some(_) => return Err("--expect takes none or some".into()),
    };
    Ok(Verb::FindWhere {
        expr: expr.to_owned(),
        want,
    })
}
