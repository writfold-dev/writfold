//! The instruction files the host gave an agent, as whole reads by the
//! host in the session ledger (#846): a rule that requires a whole read of
//! `AGENTS.md` is met by its load, for the agent it was given to. The line
//! carries the digest of the bytes the model got, which are the ones pinned
//! at session start and not the file's bytes now.
use super::{CorePolicy, VIA};
use crate::instructions::Given;
use writfold_core::extent::Lines;
use writfold_kb::guard::{event, ledger};

impl CorePolicy {
    /// The project files every agent of this session is given.
    pub(crate) fn give(&mut self, files: Vec<Given>) {
        self.given = files;
    }

    /// The same where nothing can be refused (a child's start, a cut): a
    /// line that cannot be written leaves the read owed, never credited,
    /// and the agent reads the file itself.
    pub(super) fn credit_given(&mut self, agent: u32) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "an unrecorded read is owed, never credited"
        )]
        let _ = self.record_given(agent);
    }

    /// One ledger line per project file given to `agent`. The operator's
    /// files are outside the work tree and are not reads of it.
    pub(super) fn record_given(&mut self, agent: u32) -> Result<(), String> {
        if self.given.is_empty() {
            return Ok(());
        }
        let path = ledger::path(&self.ws, &self.session)
            .ok_or("the KB is not under Git: the session ledger cannot be named")?;
        for file in &self.given {
            let mut line = event::SiteEvent::new(event::Kind::FileRead, VIA);
            line.event = "post-tool";
            line.tool = "instructions".to_owned();
            line.subject = Some(file.path.display().to_string());
            line.session = Some(self.session.clone());
            line.cwd = Some(self.cwd.display().to_string());
            line.actor_type = Some("host".to_owned());
            if agent != 0 {
                line.actor = self.names.actor_of(agent);
            }
            line.lines = Some(Lines {
                first: 1,
                returned: file.lines,
                total: file.lines,
            });
            let mut json = ledger::line(&line, self.now(), VIA, &self.cwd);
            json["digest"] = file.digest.clone().into();
            ledger::append(&path, &json)?;
            self.recorded = self.recorded.saturating_add(1);
            let _ = self.names.next_record(agent);
        }
        Ok(())
    }
}
