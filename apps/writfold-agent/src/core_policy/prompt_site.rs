//! The prompt site's lookup (#473): the names in the operator's prompt are
//! looked up in the KB before the first model request, by the same
//! matcher the plugin's `UserPromptSubmit` hook uses
//! (`writfold_kb::hook::prompt`, #477). Off unless
//! [`super::LOOKUP_OPTION`] names how many rows at most. No model call.
//! Each term that was looked up is a recorded call by the host, so a rule
//! that requires `saw:shell:writfold kb find` is met by the lookup for
//! that prompt; a term the budget cut off is not recorded. No rows is said
//! plainly in the injection, and a lookup cut short says it is partial.
use super::{CorePolicy, VIA};
use writfold_core::guard::Decision;
use writfold_harness::site::{Injection, Verdict};
use writfold_kb::guard::{event, ledger};
use writfold_kb::hook::prompt::{self, Looked};

/// The injection's source name.
pub const SOURCE: &str = "prompt-lookup";

impl CorePolicy {
    /// The prompt site: Core's session start on the first prompt, flow entry
    /// resolution (#1883), then the lookup when it is on.
    pub(super) fn prompt_site(&mut self, prompt: Option<&str>) -> Verdict {
        let mut verdict = self.start();
        if let Some(text) = prompt.filter(|_| verdict.decision == Decision::Pass) {
            let has_flows = !writfold_kb::guard::flow_text::flows(&self.ws, &self.cwd).is_empty();
            if (has_flows || text.trim().to_ascii_lowercase().starts_with("flow: none"))
                && let Ok(res) = writfold_kb::guard::followed::on_prompt(
                    &self.ws,
                    &self.cwd,
                    &self.session,
                    text,
                    None,
                    writfold_core::followed::Actor::Operator,
                )
            {
                verdict.injected.push(Injection {
                    source: "flow".into(),
                    text: format!("{}\n{}", res.notice, res.status_line),
                    required: false,
                });
            }
        }
        let Some(text) = prompt.filter(|_| self.lookup > 0 && verdict.decision == Decision::Pass)
        else {
            return verdict;
        };
        let Some(Looked { context, done }) = prompt::lookup_within(
            &self.ws,
            &self.cwd,
            self.now(),
            (text, self.lookup),
            self.lookup_budget,
        ) else {
            return verdict;
        };
        if let Err(why) = self.record_lookup(&done) {
            return Verdict::deny(
                &format!("the prompt's lookup could not be recorded: {why}"),
                "free the disk or fix the permissions of the session ledger, then submit the prompt again",
            );
        }
        verdict.injected.push(Injection {
            source: SOURCE.into(),
            text: context,
            required: false,
        });
        verdict
    }

    /// One ledger line per term looked up, as a shell call by the host.
    fn record_lookup(&mut self, terms: &[String]) -> Result<(), String> {
        let path = ledger::path(&self.ws, &self.session)
            .ok_or("the KB is not under Git: the session ledger cannot be named")?;
        for term in terms {
            let mut line = event::SiteEvent::new(event::Kind::Shell, VIA);
            line.event = "post-tool";
            line.tool = "prompt-lookup".to_owned();
            line.subject = Some(format!("writfold kb find {term}"));
            line.session = Some(self.session.clone());
            line.cwd = Some(self.cwd.display().to_string());
            line.actor_type = Some("host".to_owned());
            ledger::append(&path, &ledger::line(&line, self.now(), VIA, &self.cwd))?;
            self.recorded = self.recorded.saturating_add(1);
        }
        Ok(())
    }
}
