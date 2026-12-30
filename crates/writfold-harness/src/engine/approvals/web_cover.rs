//! A session approval for a web origin (#677): what it is held for, and
//! whether it covers a later web call. Kept apart from `ask.rs` so each file
//! stays inside its budget.
use super::held::{Form, asked};
use crate::engine::{Engine, questions::argv};
use crate::tool::{Call, Kind};
use writfold_core::native::authority::{Act, At};

/// The first word of a web call's session words: not a word a shell command
/// can start with, so a web approval never covers a command or the reverse.
pub(crate) const WEB_WORD: &str = "\u{0}web";

/// An approval's words as a person reads them: a web one names its origin.
pub(crate) fn shown_words(words: &[String]) -> String {
    match words {
        [word, origin] if word == WEB_WORD => format!("pages of {origin}"),
        _ => words.join(" "),
    }
}

/// What a session approval is held for: a command's words, or for a web
/// call `[WEB_WORD, origin]`, so an approval names exactly one origin.
pub(crate) fn session_words(call: &Call) -> Option<Vec<String>> {
    match call.kind {
        Kind::Web => Some(vec![
            WEB_WORD.to_owned(),
            crate::web::origin_of(&call.subject)?,
        ]),
        // A commit or forward session answer names a branch; worktree and push have no word cover.
        Kind::Commit | Kind::Worktree | Kind::Push | Kind::Forward => None,
        Kind::Read
        | Kind::Write
        | Kind::Shell
        | Kind::Kb
        | Kind::Skill
        | Kind::Spawn
        | Kind::Mail
        | Kind::Deliver
        | Kind::Publish
        | Kind::Ask
        | Kind::Report => argv(call),
    }
}

impl Engine {
    /// Whether a session approval covers the call: a web call by its origin,
    /// anything else by its command's words.
    pub(in crate::engine) fn covered(&self, call: &Call) -> bool {
        if !self.approvals_count() {
            return false;
        }
        match call.kind {
            Kind::Web => self.web_covered(call),
            // Judged with its branch in [`Engine::commit_needed`], or exact-only for push/worktree.
            Kind::Commit | Kind::Worktree | Kind::Push | Kind::Forward => false,
            Kind::Read
            | Kind::Write
            | Kind::Shell
            | Kind::Kb
            | Kind::Skill
            | Kind::Spawn
            | Kind::Mail
            | Kind::Deliver
            | Kind::Publish
            | Kind::Ask
            | Kind::Report => self.shell_covered(call),
        }
    }

    /// Whether a held approval is for the origin of this web call. The
    /// origin alone is compared, at the rung of an origin: what rung the
    /// call is at is [`Engine::every_time`]'s word and `permit`'s.
    fn web_covered(&self, call: &Call) -> bool {
        let Some(origin) = crate::web::origin_of(&call.subject) else {
            return false;
        };
        if self.every_time(call) {
            return false;
        }
        let page = asked(Act::Fetch, At::Beyond, self.one_name(&origin));
        self.answered(|form| matches!(form, Form::Origin(_)), &page)
    }
}
