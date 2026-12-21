//! The approvals the operator can see and end (`/approvals`, #547): what
//! is in force, what was given once, and a revoke of one in force.
pub(super) mod web_cover;
use super::Engine;
use crate::{
    event::{Command, View},
    id::AgentId,
};
use writfold_core::native::approval::Reach;

impl Engine {
    /// The operator revoked a session approval.
    pub(crate) fn revoke(&mut self, approval: u64, out: &mut Vec<Command>) {
        let known = self.approvals.iter().any(|held| held.id == approval);
        self.approvals.retain(|held| held.id != approval);
        let text = if known {
            format!("approval {approval} revoked: its command asks again")
        } else if self.once.iter().any(|held| held.id == approval) {
            format!("approval {approval} was given once and is spent; nothing to revoke")
        } else {
            format!("no approval {approval}")
        };
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text,
        }));
        self.show_approvals(out);
    }

    /// The operator asked to see the approvals.
    pub(crate) fn list_approvals(&self, out: &mut Vec<Command>) {
        let held = self.granted();
        let text = if held.is_empty() {
            "no approvals this session".to_owned()
        } else {
            let rows: Vec<String> = held.iter().map(crate::event::Granted::row).collect();
            format!("approvals\n{}", rows.join("\n"))
        };
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text,
        }));
    }

    /// Every approval given: those in force, then those spent.
    pub(super) fn granted(&self) -> Vec<crate::event::Granted> {
        let session = self.approvals.iter().map(|held| crate::event::Granted {
            id: held.id,
            once: false,
            reach: match held.reach {
                Reach::Outside => "no sandbox".to_owned(),
                Reach::Network => "the network".to_owned(),
            },
            words: held.words.join(" "),
            digest: held.digest.clone(),
        });
        let mut all: Vec<_> = session.chain(self.once.iter().cloned()).collect();
        all.sort_by_key(|g| g.id);
        all
    }
}
