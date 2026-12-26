//! Which `kb` verbs only read: one table for the operator's `/kb`, for a
//! session held by its attempts and for the grant a `kb` call needs.
use writfold_harness::wants::Act;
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

/// The grant a `kb` line needs (#1556): the gate's for a gate verb; the
/// plan's for a plan verb, and for every verb that is not a read, since it
/// may write into the KB; the `kb` read grant for the rest. A line that
/// does not parse runs nothing: the tool answers it with its usage, under
/// the grant its first word names.
pub(crate) fn act(line: &str) -> Act {
    use writfold_app::kb::args::{Parsed, parse};
    let words = crate::tools::kb::words(line).unwrap_or_default();
    match parse(&words, std::path::PathBuf::from("/")) {
        Parsed::Request(request) => act_of(&request.verb),
        Parsed::Help(_) | Parsed::Usage(_) | Parsed::Refused(_) => {
            match words.first().map(String::as_str) {
                Some("gate") => Act::Gate,
                Some("plan" | "checkpoint") => Act::Plan,
                _ => Act::Kb,
            }
        }
    }
}

fn act_of(verb: &Verb) -> Act {
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => act_of(verb),
        Verb::Gate(_) => Act::Gate,
        Verb::Plan(_) => Act::Plan,
        verb if reads(verb) => Act::Kb,
        _ => Act::Plan,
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
