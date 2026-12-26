//! Verbs the `kb` tool refuses for what they would do with a file or with
//! standard input.

/// A reading verb that also writes a file at a path the line names: the
/// `kb` tool's effect is a read, which no edit or command grant bounds.
pub(super) fn writes_a_file(verb: &writfold_kb::Verb) -> bool {
    use writfold_kb::Verb;
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => writes_a_file(verb),
        verb => matches!(
            verb,
            Verb::Impact {
                manifest: Some(_),
                ..
            }
        ),
    }
}

/// A verb that reads its input from standard input, which here is the
/// session's own and holds nothing for a call.
pub(super) fn reads_stdin(verb: &writfold_kb::Verb) -> bool {
    use writfold_kb::Verb;
    use writfold_kb::gate::{GateVerb, checklist::Rows};
    use writfold_kb::plan::PlanVerb;
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => reads_stdin(verb),
        Verb::Gate(GateVerb::CoverBatch(batch)) => matches!(batch.from, Rows::Stdin),
        Verb::Plan(PlanVerb::Set { from, .. }) => {
            from.as_ref().is_some_and(|from| from.as_os_str() == "-")
        }
        _ => false,
    }
}
