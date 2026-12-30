//! The post-tool site's report of the files a shell or write call touched (#748, #1405).
use super::{CorePolicy, Value, site_event};
use std::path::Path;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Kind, Outcome, Status};

/// Record paths written by a successful `Kind::Write` tool call so
/// commit-seal provenance (#1405) can attribute changed hunks to it.
pub(super) fn record_written_paths(
    seen: &crate::seen::Seen,
    cwd: &Path,
    agent: u32,
    call: &Call,
    outcome: Option<&Outcome>,
) {
    if call.kind != Kind::Write || !outcome.is_some_and(|done| done.status == Status::Ok) {
        return;
    }
    let who = AgentId(agent);
    if !call.subject.is_empty() {
        let abs = writfold_kb::guard::paths::absolute(cwd, Path::new(&call.subject));
        seen.record_write_call(who, call.id, &abs);
    }
    if let Ok(args) = serde_json::from_str::<Value>(&call.args) {
        for key in ["path", "to"] {
            if let Some(p) = args.get(key).and_then(Value::as_str) {
                let abs = writfold_kb::guard::paths::absolute(cwd, Path::new(p));
                seen.record_write_call(who, call.id, &abs);
            }
        }
    }
}

/// Before anything of the session runs: the repositories the host may run
/// Git in are the ones here now, and a resumed session's are the ones its
/// record says (`writfold_runtime::git::host`).
pub(super) fn repositories(
    ws: &writfold_kb::workspace::Workspace,
    cwd: &Path,
    id: &str,
) -> Result<(), String> {
    let git_dir = ws.repo.as_ref().map(|repo| repo.git_dir.as_path());
    let record = git_dir.map(|dir| dir.join("writfold/host-git").join(id));
    let earlier = git_dir.is_some_and(|dir| crate::journal::path(dir, id).exists());
    writfold_runtime::git::host::open(record.as_deref(), &[&ws.root, cwd], earlier)
        .map_err(|why| format!("the session cannot start: its repositories: {why}"))
}

impl CorePolicy {
    /// A shell call that returned: the files the harness attributed to it
    /// that a write rule takes and nothing judged are reported as the hook
    /// site reports them (#748); never a refusal, never added to context.
    pub(super) fn shell_written(&mut self, agent: u32, call: &Call, outcome: Option<&Outcome>) {
        let Some((from, wrote)) = (call.kind == Kind::Shell)
            .then(|| self.seen.shell_taken(call.id))
            .flatten()
        else {
            return;
        };
        let mut input = site_event::of(self, agent, call, outcome).canonical();
        input.insert("tool_use_id".into(), Value::from(call.id.0.to_string()));
        let cwd = self.cwd_of(agent);
        let now = self.now();
        if let Some(files) = wrote.as_deref() {
            let who = writfold_harness::id::AgentId(agent);
            for file in files {
                self.seen.record_write_call(who, call.id, file);
            }
        }
        // The ledger line and the log entry are the report; the text is the
        // hook's stderr line, and a terminal UI has no stderr to give it.
        writfold_kb::guard::after::native::written(
            &self.ws,
            &input,
            wrote.as_deref(),
            (from, &cwd, now),
        );
    }
}
