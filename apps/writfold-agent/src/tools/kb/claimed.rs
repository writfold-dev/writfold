//! What a `kb` call does, and what it holds when it starts: a gate's
//! command, and each checker of `stale` and `check` (#1280).
use super::{Kb, network_approved, words};
use crate::tools::effects::asks_checkers;
use writfold_harness::claim::Claims;
use writfold_harness::tool::Call;
use writfold_harness::wants::{Act, Wants};
use writfold_kb::stale::checker::{Checkers, installed};

impl Kb {
    /// What the line of `call` does, its KB's checkers among it.
    pub(super) fn wants(&self, call: &Call) -> Result<Wants, String> {
        let asks = words(&call.subject).is_ok_and(|words| asks_checkers(&words));
        let checkers = match asks {
            true => installed(&self.kb),
            false => Vec::new(),
        };
        crate::tools::effects::kb(call, &checkers)
    }

    /// Claim what the call does: whether a gate has its network and its
    /// free run, and how the checkers start.
    pub(super) fn claimed(
        &self,
        call: &Call,
        claims: &Claims<'_>,
    ) -> Result<((bool, bool), Checkers), String> {
        let wants = self.wants(call)?;
        // A gate run free is claimed as a command is, before it starts, and
        // so is what each checker starts with.
        let held = wants.would.into_iter().filter(|want| claims.holds(want));
        let mut network = Vec::new();
        for want in wants.must.into_iter().chain(held) {
            if want.act == Act::Reach {
                network.extend(want.name.first().cloned());
            }
            claims.act(want)?;
        }
        for file in self.named(call.agent, &call.subject) {
            claims.path(Act::Read, &file)?.of(Act::Read)?;
        }
        let checkers = match claims.free() {
            true => Checkers::Free,
            false => Checkers::Sandboxed {
                network,
                tools: self.roots.now().tools(),
            },
        };
        Ok(((network_approved(claims), claims.free()), checkers))
    }
}
