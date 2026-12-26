//! The approvals the operator can see and end (`/approvals`, #547): what
//! is in force, what was given once, and a revoke of one in force.
pub(super) mod commits;
mod exact;
pub(super) use exact::guarded_send;
pub(super) mod folders;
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
use writfold_core::native::approval::{self, Mode, Reach};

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
        let known = self.approvals.iter().any(|held| held.id == approval);
        self.approvals.retain(|held| held.id != approval);
        if self
            .network
            .as_ref()
            .is_some_and(|held| held.id == approval)
        {
            self.network = None;
            let text = format!("approval {approval} revoked: the network is asked again");
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text,
            }));
            out.push(Command::Show(View::Mode(self.mode_shown())));
            return;
        }
        let folders = self.kept.iter().any(|kept| kept.id == approval);
        self.kept.retain(|kept| kept.id != approval);
        let branch = self.commits.iter().any(|held| held.id == approval);
        self.commits.retain(|held| held.id != approval);
        let text = if known {
            format!("approval {approval} revoked: its command asks again")
        } else if branch {
            format!("approval {approval} revoked: a commit on its branch is asked again")
        } else if folders {
            format!("approval {approval} revoked: its folders are asked again")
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
        let command = numbers(&words);
        let publishes = self.reaches_of(call).contains(&Rung::Publish);
        self.approvals
            .iter()
            .filter(|held| !publishes || crate::standings::posts(&held.words.join(" ")))
            .any(|held| approval::covers(held.reach, &numbers(&held.words), reach, Some(&command)))
    }

    /// Every approval given: those in force, then those spent.
    pub(super) fn granted(&self) -> Vec<crate::event::Granted> {
        let session = self.approvals.iter().map(|held| crate::event::Granted {
            id: held.id,
            once: false,
            reach: match held.reach {
                Reach::Outside => "no sandbox, this exact command".to_owned(),
                Reach::Network => "the network".to_owned(),
            },
            words: web_cover::shown_words(&held.words),
            digest: held.digest.clone(),
        });
        let folders = self.kept.iter().map(|kept| crate::event::Granted {
            id: kept.id,
            once: false,
            reach: "folders, read-only".to_owned(),
            words: kept.paths.join(" "),
            digest: kept.digest.clone(),
        });
        let network = self.network.iter().map(network::Network::row);
        let mut all: Vec<_> = (session.chain(folders).chain(network))
            .chain(self.commits.iter().map(commits::Branch::row))
            .chain(self.once.iter().cloned())
            .collect();
        all.sort_by_key(|g| g.id);
        all
    }
}
