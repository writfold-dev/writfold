//! What the operator answered or typed, as the event the engine takes.
use super::super::models::model_event;
use writfold_harness::event::Event;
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
        | Command::Tools
        | Command::Settle
        | Command::Usage
        | Command::ShowPlan
        | Command::Diff
        | Command::Find(_)
        | Command::Mode(_)
        | Command::Kb(_)
        | Command::Skills
        | Command::Load(_)
        | Command::Agents(_)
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

/// The session `/new` or `/resume ID` opens, or why not now.
pub(super) fn open_next(
    command: &Command,
    (present, scene, busy): (&super::Present, &super::Scene, bool),
    folder: &crate::sessions::Folder,
) -> Result<super::Opening, String> {
    if scene.starting {
        return Err(super::starting::REFUSED.to_owned());
    }
    if busy || !scene.asks.is_empty() {
        return Err("a turn is running: press esc to stop it, then try again".to_owned());
    }
    let (session, run) = match command {
        Command::Resume(id) => (id.clone(), Some(folder.check(id)?)),
        _ => (crate::launch::fresh_session(), None),
    };
    let model = scene.model.as_ref().unwrap_or(&present.models.used);
    Ok(super::Opening {
        confirm: run.is_none() && scene.mode_in_force() == super::Mode::Confirm,
        session,
        run,
        model: model.clone(),
    })
}

/// A step the engine takes.
pub(super) fn act(step: super::Step, live: &super::Live, scene: &super::Scene) {
    use super::{AgentId, Step, send, stop};
    let event = match step {
        Step::Submit(text) => Event::Prompt {
            agent: AgentId::MAIN,
            text,
            blocks: Vec::new(),
        },
        Step::TakeBack => Event::TakeBack,
        Step::Mail(to, text) => Event::OperatorMail {
            from: writfold_harness::bus::Sender::Operator,
            id: None,
            to,
            text,
        },
        Step::Mode(mode) => Event::Mode(mode),
        Step::Rewind(keep) => Event::Rewind {
            agent: AgentId::MAIN,
            keep,
        },
        Step::Slash(command) => match command_event(command) {
            Some(event) => event,
            None => return,
        },
        Step::Stop(agent) => return stop(live, scene, agent),
        Step::StopTask(id) => {
            let by = writfold_core::native::task::Stopper::Operator;
            drop(live.tasks.stop(id, by));
            return send(
                live,
                Event::Task(writfold_harness::event::TaskEvent::Stop { id, by }),
            );
        }
        Step::Interrupt => return stop(live, scene, AgentId::MAIN),
        Step::Continue
        | Step::Login
        | Step::Auth(_)
        | Step::Allow { .. }
        | Step::Report(_)
        | Step::Offer(_)
        | Step::Opened(_)
        | Step::Goal(_)
        | Step::Answer(_)
        | Step::Quit => return,
    };
    send(live, event);
}
