//! The report bound to its invocation (#531, #527, #478): when a spawn of a
//! declared profile returns, and exactly one delivery mode of the KB lists
//! `invocation.bound` for that profile, the child's final message is
//! recorded as a delivery candidate of that mode, naming the invocation
//! `agent prepare` made at the spawn (`deliver prepare --invocation`). What
//! the check judges is the records, never what the report says. No such
//! mode: nothing is required and nothing is recorded. Several: the spawn's
//! return is refused, naming them, because a choice here would be a guess.
//!
//! Once filed, the mode's checks run over the report's own bytes with the
//! evaluation `writfold kb deliver check` runs (#475): receipts are
//! recorded as there, and what is not yet met (an attestation a person
//! owes, a failed prose rule) is told to the parent with the report, never
//! used to withhold it. A check that cannot run withholds the return: an
//! undecided site never passes.
use super::CorePolicy;
use writfold_core::guard::Decision;
use writfold_harness::{
    site::{Injection, Verdict},
    tool::{Call, Outcome},
};
use writfold_kb::deliver::{DeliverVerb, candidate::Prepare as Report, mode};
use writfold_kb::{Request, Verb};

/// The names of the delivery modes in `.writfold/deliveries/`, sorted.
pub(super) fn mode_names(root: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(".writfold").join("deliveries"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_suffix(".toml").map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

/// The candidate `deliver prepare` filed: `.../deliveries/ID/candidate.md`.
fn candidate_of(text: &str) -> Result<String, String> {
    (text.lines())
        .find_map(|line| {
            let rest = line.split("/deliveries/").nth(1)?;
            rest.split('/').next().map(str::to_owned)
        })
        .ok_or_else(|| "deliver prepare named no candidate".to_owned())
}

/// The most of the checks' report the parent is told, in characters.
const SHOWN: usize = 4_000;

impl CorePolicy {
    /// The checks over the filed report, as `deliver check` runs them. What
    /// they find unmet is told to the parent beside the report.
    fn checked(&self, candidate: &str) -> Result<Option<Injection>, String> {
        let done = writfold_kb::deliver::site::check(
            &self.ws.root,
            &self.cwd,
            &self.session,
            (candidate, self.run.as_deref()),
            Some(self.now()),
        )?;
        if done.ready {
            return Ok(None);
        }
        let report: String = done.text.trim_end().chars().take(SHOWN).collect();
        Ok(Some(Injection {
            source: "subagent-return".into(),
            text: format!("the report is not ready under its delivery mode:\n{report}"),
            required: false,
        }))
    }

    /// The modes whose `invocation.bound` accepts reports of `profile`.
    fn modes_for(&self, profile: &str) -> Vec<String> {
        (mode_names(&self.ws.root).into_iter())
            .filter(|name| {
                mode::mode(&self.ws.root, name).is_ok_and(|found| {
                    found.agent.as_deref() == Some(profile)
                        && found.every_check().any(|check| check == "invocation.bound")
                })
            })
            .collect()
    }

    /// A spawn returned: record it like any result, then bind a profile's
    /// report to its invocation where a mode asks for it.
    pub(super) fn returned(
        &mut self,
        agent: u32,
        call: &Call,
        outcome: Option<&Outcome>,
        said: Option<&str>,
    ) -> Verdict {
        let recorded = self.post(agent, call, outcome);
        if recorded.decision != Decision::Pass {
            return recorded;
        }
        let Some((profile, invocation)) = self.invocations.remove(&call.id) else {
            return recorded;
        };
        let modes = self.modes_for(&profile);
        let [mode] = modes.as_slice() else {
            return match modes.len() {
                0 => recorded,
                _ => Verdict::deny(
                    &format!(
                        "the report of {profile} is not bound: the delivery modes {} all list invocation.bound for it",
                        modes.join(", ")
                    ),
                    "keep one delivery mode with agent = \"<profile>\", then spawn again",
                ),
            };
        };
        let report = said.unwrap_or_default();
        let bound = match report.trim() {
            "" => Err(
                "the child ended without a final message, so there is no report to bind".to_owned(),
            ),
            _ => self.bind(&(mode, &invocation), report, call),
        };
        match bound.and_then(|(note, candidate)| self.checked(&candidate).map(|said| (note, said)))
        {
            Ok((note, said)) => Verdict {
                record: recorded.record.map(|record| format!("{record}; {note}")),
                injected: said.into_iter().collect(),
                ..recorded
            },
            Err(why) => Verdict::deny(
                &format!(
                    "the report of {profile} could not be bound to invocation {invocation}: {why}"
                ),
                &format!(
                    "writfold kb deliver prepare --mode {mode} --from REPORT --invocation {invocation}"
                ),
            ),
        }
    }

    /// `deliver prepare --mode MODE --from REPORT --invocation ID`, in process.
    fn bind(
        &self,
        (mode, invocation): &(&String, &String),
        report: &str,
        call: &Call,
    ) -> Result<(String, String), String> {
        let Some(run) = self.run.clone() else {
            return Err("this session has no run to record the report in".into());
        };
        let work = std::env::temp_dir().join(format!(
            "writfold-report-{}-{}-{}",
            std::process::id(),
            self.session,
            call.id.0
        ));
        std::fs::create_dir_all(&work).map_err(|why| format!("{}: {why}", work.display()))?;
        let from = work.join("report.md");
        std::fs::write(&from, report).map_err(|why| why.to_string())?;
        let verb = Verb::Deliver(DeliverVerb::Prepare(Report {
            mode: (*mode).clone(),
            from,
            audience: None,
            destination: None,
            run: Some(run),
            invocation: Some((*invocation).clone()),
            parts: Vec::new(),
        }));
        let request = Request {
            verb,
            kb: Some(self.ws.root.clone()),
            cwd: self.cwd.clone(),
            budget: writfold_kb::DEFAULT_BUDGET,
            cursor: None,
            json: false,
            now: self.clock,
            probe: writfold_kb::write::no_probe,
            contain: Default::default(),
        };
        let done = writfold_kb::run(&request);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a leftover temporary file does not change what is reported"
        )]
        let _ = std::fs::remove_dir_all(&work);
        match done {
            Ok(out) if out.exit == 0 => {
                let candidate = candidate_of(&out.text)?;
                let note = format!("report bound to invocation {invocation} in mode {mode}");
                Ok((note, candidate))
            }
            Ok(out) => Err(out.text.trim().to_owned()),
            Err(why) => Err(why.to_string()),
        }
    }
}
