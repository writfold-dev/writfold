//! The approvals the operator can see and end (`/approvals`, #547): what
//! is in force, what was given once, and a revoke of one in force.
pub(super) mod commits;
pub(super) mod folders;
pub(super) mod network;
pub(super) mod unasked;
pub(super) mod web_cover;
pub(super) mod work;
mod worktree;
use super::ask::Open;
use super::{Engine, questions::argv};
use crate::standings::Reach as Rung;
use crate::wants::numbers;
use crate::{
    event::{Answer, Command, Lasts, View},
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

/// What the box of one call left standing for the session: the approvals
/// and work folders numbered after the first mark and up to the second.
#[derive(Clone, Debug, Default)]
pub(crate) struct Yes {
    approvals: (u64, u64),
    work: (u64, u64),
    /// One that passed the call ended before it started.
    pub lapsed: bool,
}

impl Yes {
    pub(super) fn ended() -> Self {
        Yes {
            lapsed: true,
            ..Yes::default()
        }
    }

    pub(super) fn left(&self) -> bool {
        self.approvals.0 < self.approvals.1 || self.work.0 < self.work.1
    }
}

impl Engine {
    /// How many approvals and work folders were numbered so far.
    pub(super) fn issued(&self) -> (u64, u64) {
        (self.next_approval, self.next_work)
    }

    fn left_standing(&mut self, (agent, pos): (AgentId, usize), before: (u64, u64)) {
        let (approvals, work) = self.issued();
        if let Some(record) = self.record_at(agent, pos) {
            record.yes.approvals = (before.0, approvals);
            record.yes.work = (before.1, work);
        }
    }

    /// Whether something the box left standing was taken back.
    pub(super) fn ended_since(&self, yes: &Yes) -> bool {
        let standing = |id: u64| {
            (self.approvals.iter().map(|held| held.id))
                .chain(self.kept.iter().map(|held| held.id))
                .chain(self.commits.iter().map(|held| held.id))
                .chain(self.network.iter().map(|held| held.id))
                .any(|held| held == id)
        };
        let folder = |id: u64| self.work.iter().any(|held| held.id == id);
        (yes.approvals.0..yes.approvals.1).any(|at| !standing(at.saturating_add(1)))
            || (yes.work.0..yes.work.1).any(|at| !folder(at.saturating_add(1)))
    }

    /// What a yes of `answer` leaves standing for the session. `once`:
    /// there is no session form of an owed step, nor of what the agent was
    /// not given.
    pub(super) fn kept_yes(
        &mut self,
        open: &Open,
        pos: usize,
        (answer, words, folders): (Answer, usize, bool),
        once: bool,
        out: &mut Vec<Command>,
    ) {
        let before = self.issued();
        // A yes to the box of the network names no words.
        if answer == Answer::Session && open.network && words == 0 {
            self.remember_network(&open.call, out);
        } else if answer == Answer::Session && !once {
            self.remember_branch(&open.call, out);
            self.remember(&open.call, words, out);
        }
        if folders && answer != Answer::Refuse && !once {
            self.keep_work(&open.call, out);
            self.keep(&open.call, out);
            self.list_model(&open.call);
        }
        self.left_standing((open.agent, pos), before);
    }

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
        if self.every_time(call) {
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
                Reach::Outside => "no sandbox".to_owned(),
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
