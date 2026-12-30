//! Append-only transcript row stream folded from a session journal for `wait`
//! (#1082), sharing the engine replay with `show` (#1843).
use super::model::first_line;
use crate::journal::fate::{Fate, Outcome};
use writfold_harness::{
    bus::Sender, engine::ended_word, event::View, id::AgentId, tool::Status, turn::Ended,
};

/// Cohesive stream state accumulated beside `show::fold::State` (#1082).
#[derive(Default)]
pub(super) struct StreamState {
    pub messages: super::model::Messages,
    pub rows: Vec<String>,
    pub fates: Vec<(usize, Fate)>,
    pub ended: Option<Ended>,
    pub earliest_at: Option<u64>,
    pub latest_at: Option<u64>,
    pub skipped_unknown: usize,
}

impl StreamState {
    pub(super) fn note_at(&mut self, at: Option<u64>) {
        if let Some(secs) = at {
            self.earliest_at = Some(self.earliest_at.map_or(secs, |prev| prev.min(secs)));
            self.latest_at = Some(self.latest_at.map_or(secs, |prev| prev.max(secs)));
        }
    }

    pub(super) fn duration_s(&self) -> Option<u64> {
        self.earliest_at
            .zip(self.latest_at)
            .map(|(lo, hi)| hi.saturating_sub(lo))
    }

    pub(super) fn on_fate(&mut self, fate: &Fate) {
        let idx = self.rows.len();
        self.fates.push((idx, fate.clone()));
        self.rows.push(format_fate(fate));
    }

    pub(super) fn on_view(&mut self, view: &View) {
        push_view(&mut self.rows, view);
        if let View::TurnEnded { agent, how } = view
            && *agent == AgentId::MAIN
        {
            self.ended = Some(*how);
        }
    }
}

pub(super) fn push_view(rows: &mut Vec<String>, view: &View) {
    match view {
        View::Prompt { agent, text, .. } if *agent == AgentId::MAIN => {
            rows.push(format!("prompt: {}", first_line(text)));
        }
        View::Text { agent, text } if *agent == AgentId::MAIN => {
            for line in text.lines() {
                if !line.trim().is_empty() {
                    rows.push(format!("▸ {line}"));
                }
            }
        }
        View::CallStarted { tool, subject, .. } => {
            rows.push(format!("● {tool}({subject})"));
        }
        View::CallFinished {
            call,
            status,
            trailer,
            ..
        } => {
            let word = match status {
                Status::Ok => "ok",
                Status::Error => "error",
                Status::Lost => "lost",
            };
            rows.push(format!("  #{}: {word} {trailer}", call.0));
        }
        View::Refused { site, reason, .. } => {
            rows.push(format!(
                "✗ refused at {}: {}",
                site.name(),
                first_line(reason)
            ));
        }
        View::MailQueued { from, to, text } => {
            let who = sender_word(*from);
            rows.push(format!(
                "mail queued ({who} -> {}): {}",
                to.0,
                first_line(text)
            ));
        }
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => {
            rows.push(format!("status: {}", ended_word(Some(*how))));
        }
        _ => {}
    }
}

pub(super) fn format_fate(fate: &Fate) -> String {
    match fate.outcome {
        Outcome::Delivered => format!("delivered: {}", fate.id),
        Outcome::Refused => {
            let why = fate.reason.as_deref().unwrap_or("refused");
            format!("refused: {}, {why}", fate.id)
        }
        Outcome::Bounced => {
            let why = fate.reason.as_deref().unwrap_or("the turn ended first");
            format!("bounced: {}, {why}; next: --resume", fate.id)
        }
        Outcome::Lapsed => {
            let why = fate.reason.as_deref().unwrap_or("no sitting took it");
            format!("lapsed: {}, {why}; next: --resume", fate.id)
        }
        Outcome::Skipped => {
            let why = fate.reason.as_deref().unwrap_or("unfit");
            format!("skipped: {}, {why}", fate.id)
        }
    }
}

fn sender_word(from: Sender) -> &'static str {
    match from {
        Sender::Operator => "operator",
        Sender::Program => "program",
        Sender::Agent(_) => "agent",
    }
}
