//! What the operator answered or typed, as the event the engine takes.
use super::super::models::model_event;
use writfold_harness::event::{Count, Event};
use writfold_harness_view::{decide::Reply, slash::Command};

/// What the operator answered, as the engine takes it: a choice for a
/// question, an answer for a permission.
pub(crate) fn answer_event(reply: Reply) -> Event {
    match reply.choice {
        Some(choice) => Event::OperatorChose {
            request: reply.request,
            choice,
        },
        None => Event::OperatorAnswer {
            request: reply.request,
            answer: reply.answer,
            words: reply.words,
            folders: reply.folders,
            said: reply.said,
            digest: reply.digest,
        },
    }
}

/// What a command of the composer is, as the engine takes it.
pub(super) fn command_event(command: Command) -> Option<Event> {
    match command {
        Command::Approvals => Some(Event::ListApprovals),
        Command::Dismiss => Some(Event::Uncertain(Count::Dismissed)),
        Command::Revoke(approval) => Some(Event::Revoke { approval }),
        Command::Model(choice, _) => Some(model_event(choice)),
        Command::Compact(words) => Some(Event::Compact { asked: Some(words) }),
        // Signing in is the loop's own (`signin`); the engine gets only
        // the mode it changed to. Help and leaving are the presenter's.
        Command::Work(_)
        | Command::Goal(_)
        | Command::Login
        | Command::Logout
        | Command::Status
        | Command::Usage
        | Command::ShowPlan
        | Command::Diff
        | Command::Mode(_)
        | Command::Kb(_)
        | Command::Skills
        | Command::Load(_)
        | Command::Agents
        | Command::Agent(_)
        | Command::Help
        | Command::Quit
        | Command::Models
        // The presenter makes these a `Model` before they reach the loop.
        | Command::Efforts
        | Command::Effort { .. }
        | Command::Sessions
        | Command::Reports
        | Command::Report(_)
        | Command::Resume(_)
        | Command::New => None,
    }
}
