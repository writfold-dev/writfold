//! Check the identities in a done event against its step's snapshot, not
//! today's definitions, verdicts or premise revisions.
use writfold_core::gate::premise::same_set;

fn matches<'a>(declared: &[String], recorded: impl Iterator<Item = &'a String>) -> bool {
    let bytes = |id: &String| id.as_bytes().to_vec();
    let expected: Vec<_> = declared.iter().map(bytes).collect();
    let found: Vec<_> = recorded.map(bytes).collect();
    same_set(&expected, &found)
}

/// Both event versions record IDs in declaration order. `deliver:` and
/// `posted:` are separate step words; an implicit `agent:` pin is not one.
pub(in crate::plan) fn validate(graph: &super::Graph) -> Result<(), String> {
    for step in &graph.steps {
        let Some((path, done)) = &step.done else {
            continue;
        };
        if !matches(&step.gates, done.met.iter().map(|m| &m.gate)) {
            return Err(format!("{path}: met gates do not match {}", step.path));
        }
        if !matches(&step.premises, done.premises.iter().map(|p| &p.record)) {
            return Err(format!(
                "{path}: recorded premises do not match {}",
                step.path
            ));
        }
    }
    Ok(())
}
