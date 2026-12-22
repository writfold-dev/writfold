//! Spawn by profile at the `subagent-start` site (#531). The call is
//! judged like any call first. A spawn of a declared profile is then
//! `agent prepare` in process: the closure, the `needs`, the packet and
//! the invocation the report will be bound to. What `prepare` refuses is
//! the spawn's refusal, in its own words with its `next:` line. A name that
//! is not a declared profile is a spawn with what the call itself asks.
use super::CorePolicy;
use writfold_core::guard::Decision;
use writfold_harness::{site::Verdict, tool::Call};
use writfold_kb::agents::{AgentVerb, DefKind, prepare::Prepare, refs::Table};
use writfold_kb::{Request, Verb};

/// The task a spawn call carries: `task` of a JSON object, else the text.
fn task_of(args: &str) -> String {
    serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .and_then(|value| value.get("task")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| args.to_owned())
}

/// Whether the call says the name is a declared profile's.
fn named(args: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(args)
        .is_ok_and(|value| value[crate::declared::PROFILE] == true)
}

/// A profile asked for by an ID no file declares: nothing starts (#915).
fn undeclared(id: &str, table: &Table) -> Verdict {
    let mut ids: Vec<&str> = (table.defs.iter())
        .filter(|def| def.kind == DefKind::Agent)
        .map(|def| def.id.as_str())
        .collect();
    ids.sort_unstable();
    let known = if ids.is_empty() {
        "none".to_owned()
    } else {
        ids.join(", ")
    };
    Verdict::deny(
        &format!("no profile {id} is declared; declared: {known}"),
        "spawn with `name` for a child without a profile",
    )
}

/// The invocation `prepare` printed: `invocation ID PROFILE at STEP`.
fn invocation_of(text: &str) -> Result<String, String> {
    (text.lines())
        .find_map(|line| line.strip_prefix("invocation "))
        .and_then(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .ok_or_else(|| "agent prepare named no invocation".to_owned())
}

impl CorePolicy {
    pub(super) fn subagent_start(&mut self, agent: u32, call: &Call) -> Verdict {
        let verdict = self.pre(agent, call);
        if verdict.decision != Decision::Pass {
            return verdict;
        }
        let table = crate::profiles::table(&self.ws.root, &self.cwd);
        if table.find(DefKind::Agent, &call.subject).is_none() {
            return match named(&call.args) {
                true => undeclared(&call.subject, &table),
                false => verdict,
            };
        }
        match self.prepare(call) {
            Ok(invocation) => {
                self.invocations
                    .insert(call.id, (call.subject.clone(), invocation));
                verdict
            }
            Err(why) => Verdict::deny(&why, &format!("writfold kb agent inspect {}", call.subject)),
        }
    }

    /// `agent prepare ID` for this spawn, recorded in the run.
    fn prepare(&self, call: &Call) -> Result<String, String> {
        let Some(run) = self.run.clone() else {
            return Err("this session has no run to prepare the worker in".into());
        };
        let work = std::env::temp_dir().join(format!(
            "writfold-spawn-{}-{}-{}",
            std::process::id(),
            self.session,
            call.id.0
        ));
        std::fs::create_dir_all(&work).map_err(|why| format!("{}: {why}", work.display()))?;
        let input = work.join("task.md");
        std::fs::write(&input, task_of(&call.args)).map_err(|why| why.to_string())?;
        let verb = Verb::Agent(AgentVerb::Prepare(Prepare {
            id: call.subject.clone(),
            input,
            out: work.join("package"),
            retry_of: None,
            by: Some("writfold-agent".into()),
            run: Some(run),
            repo: Some(self.cwd.clone()),
            for_item: None,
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
        let prepared = match writfold_kb::run(&request) {
            Ok(out) if out.exit == 0 => invocation_of(&out.text),
            Ok(out) => Err(out.text.trim().to_owned()),
            Err(why) => Err(why.to_string()),
        };
        // The task file and the package were for `prepare` alone: the
        // invocation is recorded in the run. Leaving them behind cost a
        // directory in the temp directory for every spawn.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a leftover temporary file does not change what is reported"
        )]
        let _ = std::fs::remove_dir_all(&work);
        prepared
    }
}
