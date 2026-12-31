//! What a call does, in `authority::Act` (#1353), and the site that judges it.
use super::Engine;
use crate::{
    site::Site,
    tool::{Call, Kind},
    wants::{Act, Wants},
};

/// The site that judges a call before it runs.
pub(super) fn gate(held: &super::Held) -> Site {
    let call = &held.call;
    // A commit or a push typed into `run` is judged where a publish is.
    let declared = held.wants.as_ref().and_then(|said| said.as_ref().ok());
    #[cfg(test)]
    let stand_in = super::tests::declared::of(call);
    #[cfg(test)]
    let declared = Some(declared.map_or(&stand_in, |wants| &**wants));
    let publishes = declared.is_some_and(|wants| {
        crate::standings::reaches_in(&wants.must).contains(&crate::standings::Reach::Publish)
    });
    if publishes && call.kind == Kind::Shell {
        return Site::Publish;
    }
    if call.commit.as_deref().is_some_and(|p| p.proposal.is_some()) {
        return Site::PreTool;
    }
    match call.kind {
        Kind::Skill => Site::SkillLoad,
        Kind::Spawn => Site::SubagentStart,
        Kind::Mail => Site::MailSend,
        Kind::Deliver => Site::Deliver,
        // A commit, push, or fast-forward is judged where one typed into a shell is (#853, #858, #1313).
        Kind::Publish | Kind::Commit | Kind::Push | Kind::Forward => Site::Publish,
        Kind::Read
        | Kind::Write
        | Kind::Shell
        | Kind::Kb
        | Kind::Ask
        | Kind::Web
        | Kind::Report
        | Kind::Worktree => Site::PreTool,
    }
}

/// What a call's kind does, in `authority::Act`: its kind's act and, for
/// `kb`, what its tool said it needs (`Gate`, `Kb`, or `Plan`). A `kb` call
/// whose tool said nothing counts as `Plan` (#1556).
pub(crate) fn of(call: &Call, said: Option<&Wants>) -> Act {
    if matches!(call.tool.as_str(), "wait" | "stop" | "hand_over") {
        return Act::Spawn;
    }
    if call.commit.as_deref().is_some_and(|p| p.proposal.is_some()) {
        return Act::Write;
    }
    match call.kind {
        Kind::Read => Act::Read,
        Kind::Report => Act::Report,
        Kind::Write | Kind::Worktree => Act::Write,
        Kind::Shell => Act::Run,
        Kind::Web => Act::Fetch,
        Kind::Kb => {
            let needs =
                |act: Act| said.is_some_and(|wants| wants.must.iter().any(|w| w.act == act));
            match said {
                Some(_) if needs(Act::Gate) => Act::Gate,
                Some(_) if !needs(Act::Plan) => Act::Kb,
                _ => Act::Plan,
            }
        }
        Kind::Skill => Act::Skill,
        Kind::Spawn => Act::Spawn,
        Kind::Mail => Act::Mail,
        Kind::Ask => Act::Ask,
        Kind::Deliver => Act::Deliver,
        Kind::Publish => Act::Publish,
        Kind::Push => Act::Push,
        Kind::Commit | Kind::Forward => Act::Commit,
    }
}

impl Engine {
    /// [`of`] a call, with what its tool said of it.
    pub(super) fn effect(&self, call: &Call) -> Act {
        of(call, self.wants(call).ok().as_ref())
    }
}
