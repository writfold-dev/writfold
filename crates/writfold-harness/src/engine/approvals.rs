//! The approvals the operator can see and end (`/approvals`, #547): what
//! is in force, what was given once, and a revoke of one in force.
pub(super) mod commits;
mod exact;
pub(super) use exact::guarded_send;
pub(super) mod folders;
pub(super) mod held;
pub(super) mod network;
pub(super) mod unasked;
pub(super) mod web_cover;
pub(super) mod work;
mod worktree;
use super::{Engine, questions::argv};
use crate::standings::Reach as Rung;
use crate::wants::numbers;
use crate::{
    event::{Command, Lasts, View},
    id::AgentId,
    tool::Call,
};
use held::{Form, asked};
use writfold_core::native::approval::{Mode, Reach};
use writfold_core::native::authority::{Act, At};

/// How long a yes to a call that reaches for `reach` can last in `mode`:
/// what the box offers and what `/mode` says are both read here. `unsaid`:
/// nobody but the mode speaks of it, which the two yeses a mode gives need.
pub(super) fn lasts(reach: Rung, mode: Mode, unsaid: bool) -> Lasts {
    match reach {
        Rung::Network if mode == Mode::Flow && unsaid => Lasts::Session,
        Rung::Network | Rung::Outside => Lasts::Command,
        Rung::Web => Lasts::Site,
        Rung::Folders => Lasts::Folder,
        Rung::Commit if mode == Mode::Auto && unsaid => Lasts::Branch,
        Rung::Commit | Rung::Observe | Rung::Change | Rung::Publish | Rung::Deliver => Lasts::Once,
    }
}

impl Engine {
    /// The operator revoked a session approval.
    pub(crate) fn revoke(&mut self, approval: u64, out: &mut Vec<Command>) {
        let found = self.answers.iter().position(|held| held.id == approval);
        let gone = found.map(|at| self.answers.remove(at));
        let network = matches!(gone.as_ref().map(|held| &held.form), Some(Form::Network));
        let text = match gone.map(|held| held.form) {
            Some(Form::Words(_) | Form::Run { .. } | Form::Origin(_)) => {
                format!("approval {approval} revoked: its command asks again")
            }
            Some(Form::Branch { .. }) => {
                format!("approval {approval} revoked: a commit on its branch is asked again")
            }
            Some(Form::Folders(_)) => {
                format!("approval {approval} revoked: its folders are asked again")
            }
            Some(Form::Network) => {
                format!("approval {approval} revoked: the network is asked again")
            }
            None if self.once.iter().any(|held| held.id == approval) => {
                format!("approval {approval} was given once and is spent; nothing to revoke")
            }
            None => format!("no approval {approval}"),
        };
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text,
        }));
        if network {
            out.push(Command::Show(View::Mode(self.mode_shown())));
        } else {
            self.show_approvals(out);
        }
    }

    /// The operator asked to see the approvals.
    pub(crate) fn list_approvals(&self, out: &mut Vec<Command>) {
        let held = self.granted();
        let mut text = if held.is_empty() {
            "no approvals this session".to_owned()
        } else {
            let rows: Vec<String> = held.iter().map(crate::event::Granted::row).collect();
            format!("approvals\n{}", rows.join("\n"))
        };
        let unasked = self.unasked_rows();
        if !unasked.is_empty() {
            text = format!("{text}\nnot asked, counted a call\n{}", unasked.join("\n"));
        }
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text,
        }));
    }

    /// The reach a session approval by words can be held for: the network,
    /// or no sandbox at all. A commit or a push beside either is covered
    /// only by words that name it ([`Self::shell_covered`]).
    pub(super) fn held_reach(&self, call: &Call) -> Option<Reach> {
        // Nor an address that is asked about every time (#1355).
        if self.every_time(call) || self.asks_of(call).iter().any(guarded_send) {
            return None;
        }
        let mut held = None;
        for reach in self.reaches_of(call) {
            match (reach, lasts(reach, self.mode(), false)) {
                // A commit's session answer names a branch, not words
                // ([`commits`]), and a delivery has none.
                (Rung::Commit | Rung::Deliver, _) => return None,
                (Rung::Outside, Lasts::Command) => held = Some(Reach::Outside),
                (_, Lasts::Command | Lasts::Site) => held = Some(Reach::Network),
                // The folders have a session form of their own
                // ([`Engine::offered`]); words never cover them.
                (_, Lasts::Once | Lasts::Folder | Lasts::Branch | Lasts::Session) => {}
            }
        }
        held
    }

    /// Whether a session approval covers the call.
    pub(in crate::engine) fn shell_covered(&self, call: &Call) -> bool {
        let (Some(words), Some(reach)) = (argv(call), self.held_reach(call)) else {
            return false;
        };
        if !self.folders_clear(call) {
            return false;
        }
        // With no sandbox, only the very command a yes was given to.
        if reach == Reach::Outside {
            return self.run_covered(call);
        }
        let command = asked(Act::Reach, At::Beyond, numbers(&words));
        let publishes = self.reaches_of(call).contains(&Rung::Publish);
        self.answers.iter().any(|held| match &held.form {
            Form::Words(named) => {
                (!publishes || crate::standings::posts(&named.join(" "))) && held.covers(&command)
            }
            Form::Run { .. }
            | Form::Origin(_)
            | Form::Folders(_)
            | Form::Branch { .. }
            | Form::Network => false,
        })
    }
}
