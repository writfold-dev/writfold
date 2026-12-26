//! The network in `flow`, asked once a session (#1297). The yes is one
//! statement over a command's network and nothing else, and it counts only
//! where nobody but the mode speaks of it: a file's `ask` or `no`, a rule,
//! the mode itself and a right a child was not given all stand over it.
use crate::{
    engine::Engine,
    event::{Command, Granted},
    tool::{Call, Kind},
};
use writfold_core::native::approval::Mode;
use writfold_core::native::authority::Act;

/// The yes to the network. A resume keeps it, as it keeps folders.
#[derive(Debug)]
pub(crate) struct Network {
    pub id: u64,
    pub digest: String,
}

impl Network {
    pub(super) fn row(&self) -> Granted {
        Granted {
            id: self.id,
            once: false,
            reach: "the network".to_owned(),
            words: "every contained command".to_owned(),
            digest: self.digest.clone(),
        }
    }
}

impl Engine {
    /// Whether a box about `call` asks for the network of the session: the
    /// mode is `flow`, and all the call would be asked is its own network,
    /// which nobody but the mode speaks of.
    pub(in crate::engine) fn network_question(&self, call: &Call) -> bool {
        if self.mode() != Mode::Flow || call.kind != Kind::Shell || !self.approvals_count() {
            return false;
        }
        let asks = self.asks_of(call);
        !asks.is_empty()
            && (asks.iter()).all(|effect| effect.act == Act::Reach && self.unsaid(call, effect))
    }

    /// Whether the yes to the network is in force: it was given, and the
    /// mode is `flow`. A switch to another mode leaves it unread.
    pub(in crate::engine) fn network_kept(&self) -> bool {
        self.network.is_some() && self.mode() == Mode::Flow && self.approvals_count()
    }

    /// The operator said yes to the network for the session.
    pub(in crate::engine) fn remember_network(&mut self, call: &Call, out: &mut Vec<Command>) {
        if self.network.is_some() {
            return;
        }
        self.next_approval = self.next_approval.saturating_add(1);
        self.network = Some(Network {
            id: self.next_approval,
            digest: self.digest.of(call),
        });
        self.show_approvals(out);
        out.push(Command::Show(crate::event::View::Mode(self.mode_shown())));
    }
}
