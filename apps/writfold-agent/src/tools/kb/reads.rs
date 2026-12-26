//! Which `kb` verbs only read: one table for the operator's `/kb` and for
//! a session held by its attempts.
use writfold_kb::Verb;
use writfold_kb::delta::DeltaVerb;
use writfold_kb::gate::GateVerb;
use writfold_kb::plan::PlanVerb;

/// Whether a verb only reads. Judged on the verb Core parsed, not on the
/// words typed, and by name: a verb that is not here is refused.
///
/// A session held by its attempts draws its line here too (#1556). `stale`
/// and `check` start checkers: an agent's start in the sandbox, and nothing
/// they say there is stored.
pub(crate) fn reads(verb: &Verb) -> bool {
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => reads(verb),
        Verb::Gate(gate) => matches!(gate, GateVerb::Status { .. } | GateVerb::Lines { .. }),
        Verb::Plan(plan) => matches!(plan, PlanVerb::Status { .. } | PlanVerb::Compare(_)),
        Verb::Delta(delta) => match delta {
            DeltaVerb::Narrowed(delta, _) => !matches!(**delta, DeltaVerb::Mark(_)),
            delta => !matches!(delta, DeltaVerb::Mark(_)),
        },
        // `--manifest` writes the file it names.
        Verb::Impact { manifest, .. } => manifest.is_none(),
        verb => matches!(
            verb,
            Verb::Brief { .. }
                | Verb::Context { .. }
                | Verb::Path { .. }
                | Verb::Why { .. }
                | Verb::Stale { .. }
                | Verb::Find { .. }
                | Verb::FindWhere { .. }
                | Verb::FindEach { .. }
                | Verb::FindEval { .. }
                | Verb::RunsIdle { .. }
                | Verb::Runs { .. }
                | Verb::Status { .. }
                | Verb::Uses { .. }
                | Verb::Timeline { .. }
                | Verb::Resume { .. }
                | Verb::Packet { .. }
                | Verb::Lint { .. }
                | Verb::Check { .. }
        ),
    }
}

/// Whether a `kb` line may change something: write to the KB, open a run or
/// an attempt, or run a gate's command. Judged on the verb as Core parses
/// it, by the table of the verbs that read ([`reads`]), so a
/// verb that is not there, and a line that is not understood, count as a
/// change (#1556). Asking for help runs nothing.
pub(crate) fn kb_changes(line: &str) -> bool {
    use writfold_app::kb::args::{Parsed, parse};
    let Ok(words) = super::words(line) else {
        return true;
    };
    match parse(&words, std::path::PathBuf::from("/")) {
        Parsed::Request(request) => !reads(&request.verb),
        Parsed::Help(_) => false,
        Parsed::Usage(_) | Parsed::Refused(_) => true,
    }
}

#[cfg(test)]
mod tests;
