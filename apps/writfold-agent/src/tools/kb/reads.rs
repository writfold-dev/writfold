//! What a `kb` line does, by Core's table of its verbs (#1713): one reading
//! for the operator's `/kb`, for a session held by its attempts and for the
//! grant a `kb` call needs.
use super::line::{Line, Unread, judged};
use writfold_harness::wants::Act;
use writfold_kb::{Hold, Verb};

/// Whether a verb only reads. Judged on the verb Core parsed, not on the
/// words typed.
///
/// A session held by its attempts draws its line here too (#1556). `stale`
/// and `check` start checkers: an agent's start in the sandbox, and nothing
/// they say there is stored.
pub(crate) fn reads(verb: &Verb) -> bool {
    verb.offer().hold == Hold::Reads
}

/// The grant a `kb` line needs (#1556): the gate's for a gate verb; the
/// plan's for a plan verb, and for every verb that writes into the KB; the
/// `kb` read grant for the rest. A line that is not run changes nothing:
/// one that does not parse is judged by its first word.
pub(crate) fn act(line: &str) -> Act {
    let words = crate::tools::kb::words(line).unwrap_or_default();
    match judged(&words, std::path::PathBuf::from("/")) {
        Ok(Line::Core { request, .. }) => act_of(&request.verb),
        Ok(Line::Flow { .. }) => Act::Kb,
        // A line that is withheld, or names somebody else, still has its
        // verb's grant.
        Err(Unread::Help(_) | Unread::Not(_)) => {
            match writfold_app::kb::args::parse(&words, std::path::PathBuf::from("/")) {
                writfold_app::kb::args::Parsed::Request(request) => act_of(&request.verb),
                _ => match words.first().map(String::as_str) {
                    Some("gate") => Act::Gate,
                    Some("plan" | "checkpoint") => Act::Plan,
                    _ => Act::Kb,
                },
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
/// an attempt, or run a gate's command. A line that is not understood, or
/// not offered, counts as a change (#1556). Asking for help runs nothing.
pub(crate) fn kb_changes(line: &str) -> bool {
    let Ok(words) = super::words(line) else {
        return true;
    };
    match judged(&words, std::path::PathBuf::from("/")) {
        Ok(Line::Core { request, .. }) => !reads(&request.verb),
        Ok(Line::Flow { .. }) | Err(Unread::Help(_)) => false,
        Err(Unread::Not(_)) => true,
    }
}

#[cfg(test)]
mod tests;
