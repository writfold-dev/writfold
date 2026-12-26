//! A session approval for a web origin (#677): what it is held for, and
//! whether it covers a later web call. Kept apart from `ask.rs` so each file
//! stays inside its budget.
use crate::engine::{Engine, questions::argv};
use crate::tool::{Call, Kind};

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
        // A commit's session answer names a branch, never words.
        Kind::Commit | Kind::Worktree => None,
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
            // Judged with its branch in [`Engine::commit_needed`].
            Kind::Commit | Kind::Worktree => false,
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

    /// Whether a held approval is for the origin of this web call: Core's
    /// proved `native::web::covers`, over ids equal exactly when the origins
    /// are (the held origin is 0, the call's is 0 or 1).
    fn web_covered(&self, call: &Call) -> bool {
        let Some(origin) = crate::web::origin_of(&call.subject) else {
            return false;
        };
        if self.every_time(call) {
            return false;
        }
        self.approvals.iter().any(|held| {
            let [word, named] = held.words.as_slice() else {
                return false;
            };
            word == WEB_WORD && writfold_core::native::web::covers(0, u64::from(*named != origin))
        })
    }
}
