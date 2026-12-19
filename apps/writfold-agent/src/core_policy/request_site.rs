//! The model-request site (#454): before each request, the host is shown
//! the exact bytes about to leave the process and writes one ledger line
//! for them: a host-made `model-request` call whose subject is the
//! SHA-256 of those bytes and their length. A request whose line cannot be
//! written is held, never sent, so the ledger never lacks a request that
//! left. The provider's context cut stays on the proved `native::compact`.
use super::{CorePolicy, VIA};
use sha2::{Digest, Sha256};
use writfold_harness::site::Verdict;
use writfold_kb::guard::{event, ledger};

/// `sha256:` and the hex of `bytes`, then how many bytes.
pub fn witness(bytes: &str) -> String {
    let hash = Sha256::digest(bytes.as_bytes());
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex} {} bytes", bytes.len())
}

impl CorePolicy {
    pub(super) fn model_request(&mut self, bytes: Option<&str>) -> Verdict {
        let Some(bytes) = bytes else {
            return Verdict::pass();
        };
        let held = |why: &str| {
            Verdict::deny(
                &format!("the request could not be recorded: {why}"),
                "free the disk or fix the permissions of the session ledger, then ask again",
            )
        };
        let Some(path) = ledger::path(&self.ws, &self.session) else {
            return held("the KB is not under Git: the session ledger cannot be named");
        };
        let mut line = event::SiteEvent::new(event::Kind::Shell, VIA);
        line.event = "model-request";
        line.tool = "model-request".to_owned();
        line.subject = Some(witness(bytes));
        line.session = Some(self.session.clone());
        line.cwd = Some(self.cwd.display().to_string());
        line.actor_type = Some("host".to_owned());
        match ledger::append(&path, &ledger::line(&line, self.now(), VIA, &self.cwd)) {
            Ok(()) => {
                self.recorded = self.recorded.saturating_add(1);
                Verdict::recorded(&witness(bytes))
            }
            Err(why) => held(&why),
        }
    }
}
