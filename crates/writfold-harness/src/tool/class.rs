//! Closed result failure classes (#1514) and canonical question right names.
use super::{Outcome, Status};
use crate::did::Did;

/// Closed outcome class written on journal result and refusal lines (#1514).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResultClass {
    Ok,
    EditNoMatch,
    EditAmbiguous,
    EditUnread,
    EditStale,
    NotFound,
    Timeout,
    NonzeroExit,
    SandboxDenied,
    RefusedRule,
    RefusedOperator,
    OtherError,
}

impl ResultClass {
    /// Wire name written on journal lines.
    pub fn word(self) -> &'static str {
        match self {
            ResultClass::Ok => "ok",
            ResultClass::EditNoMatch => "edit_no_match",
            ResultClass::EditAmbiguous => "edit_ambiguous",
            ResultClass::EditUnread => "edit_unread",
            ResultClass::EditStale => "edit_stale",
            ResultClass::NotFound => "not_found",
            ResultClass::Timeout => "timeout",
            ResultClass::NonzeroExit => "nonzero_exit",
            ResultClass::SandboxDenied => "sandbox_denied",
            ResultClass::RefusedRule => "refused_rule",
            ResultClass::RefusedOperator => "refused_operator",
            ResultClass::OtherError => "other_error",
        }
    }

    /// Parse a wire name from a journal line.
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "ok" => ResultClass::Ok,
            "edit_no_match" => ResultClass::EditNoMatch,
            "edit_ambiguous" => ResultClass::EditAmbiguous,
            "edit_unread" => ResultClass::EditUnread,
            "edit_stale" => ResultClass::EditStale,
            "not_found" => ResultClass::NotFound,
            "timeout" => ResultClass::Timeout,
            "nonzero_exit" => ResultClass::NonzeroExit,
            "sandbox_denied" => ResultClass::SandboxDenied,
            "refused_rule" => ResultClass::RefusedRule,
            "refused_operator" => ResultClass::RefusedOperator,
            "other_error" => ResultClass::OtherError,
            _ => return None,
        })
    }

    /// Default class derived directly from structured `Outcome` fields when a
    /// tool did not set a more specific class via `Claims::classify`.
    pub fn default_for(outcome: &Outcome) -> Self {
        if outcome
            .did
            .iter()
            .any(|did| matches!(did, Did::TimedOut { .. }))
        {
            return ResultClass::Timeout;
        }
        if outcome
            .did
            .iter()
            .any(|did| matches!(did, Did::Exit(code) if *code != Some(0)))
        {
            return ResultClass::NonzeroExit;
        }
        match outcome.status {
            Status::Ok => ResultClass::Ok,
            Status::Error | Status::Lost => ResultClass::OtherError,
        }
    }
}

/// Canonical closed right name for an operator question box (#1514).
pub fn asked_right(has_question: bool, tool: &str, rung: &str) -> &'static str {
    if has_question {
        return "ask";
    }
    match rung.split(" and ").next() {
        Some("") | None if matches!(tool, "edit" | "write") => "change",
        Some("the network" | "network") => "network",
        Some("a commit" | "commit") => "commit",
        Some("the work tree" | "change") => "change",
        Some("folders") => "folders",
        Some("no sandbox" | "outside") => "outside",
        Some("a web page" | "web") => "web",
        Some("publishing" | "publish") => "publish",
        Some("delivery" | "deliver") => "deliver",
        _ => "other",
    }
}
