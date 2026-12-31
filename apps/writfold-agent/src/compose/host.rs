//! `compose` tool adapter: argument parsing, `Tool` impl, and `LookScript`
//! driving a confined Starlark [`WorkerProcess`] and storing script-proposed
//! changes in [`ProposalStore`] (#1864, #1865).
mod decode;

use super::bounds::{Bounds, DEFAULT_LOOKS};
use super::proposal::{
    EditPlanner, MAX_PROPOSAL_BYTES, MAX_PROPOSAL_FILES, ProposalStore, ProposedFile,
    ReadCacheEntry, ReadSnapshot, path_seen,
};
use super::worker::{WorkerMsg, WorkerProcess};
pub use decode::{decode_look_named, parse_args};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::port::{LookAnswer, LookScript, LookStep};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, ResultClass, Status, Tool};
use writfold_harness::wants::{Act, Places, Wants};

/// Tool declaration for `compose` in `CoreTools`.
#[derive(Clone, Default)]
pub struct ComposeTool {
    /// Session-scoped store of script-proposed changes (`change:N`).
    pub proposals: ProposalStore,
}

impl Tool for ComposeTool {
    fn name(&self) -> &'static str {
        "compose"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, _agent: AgentId, want: &Call, _places: &dyn Places) -> Result<Wants, String> {
        let _ = parse_args(&want.args)?;
        Ok(Wants::one(Act::Read))
    }

    fn run(&self, _call: &Call, _claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        error_outcome("compose must be stepped by the harness driver".into())
    }
}

/// Live stepped script wrapping a confined Starlark [`WorkerProcess`].
pub struct ComposeScript {
    agent: AgentId,
    why: Option<String>,
    worker: Option<WorkerProcess>,
    immediate: Option<(Outcome, ResultClass)>,
    max_looks: usize,
    looks_seen: usize,
    proposals: ProposalStore,
    planner: Box<dyn EditPlanner>,
    pending_read: Option<String>,
    read_cache: BTreeMap<PathBuf, ReadCacheEntry>,
    planned_files: Vec<ProposedFile>,
    planned_paths: Vec<PathBuf>,
    planned_bytes: usize,
    next_marker: u64,
}

impl ComposeScript {
    /// Start a live confined worker for `call`, collecting in-memory edits via
    /// `planner` and registering any completed proposal in `proposals`.
    pub fn start(
        call: &Call,
        proposals: ProposalStore,
        planner: Box<dyn EditPlanner>,
    ) -> Box<dyn LookScript> {
        let parsed = match parse_args(&call.args) {
            Ok(p) => p,
            Err(why) => {
                return Box::new(Self::immediate(
                    call.agent,
                    proposals,
                    planner,
                    error_outcome(why),
                    DEFAULT_LOOKS,
                ));
            }
        };
        let bounds = Bounds::with_looks(parsed.looks);
        match WorkerProcess::spawn(&parsed.script, bounds) {
            Ok(worker) => Box::new(Self {
                agent: call.agent,
                why: parsed.why,
                worker: Some(worker),
                immediate: None,
                max_looks: parsed.looks,
                looks_seen: 0,
                proposals,
                planner,
                pending_read: None,
                read_cache: BTreeMap::new(),
                planned_files: Vec::new(),
                planned_paths: Vec::new(),
                planned_bytes: 0,
                next_marker: 0,
            }),
            Err(why) => Box::new(Self::immediate(
                call.agent,
                proposals,
                planner,
                error_outcome(format!(
                    "compose worker failed to start: {why}\n0 looks; nothing changed; nothing proposed"
                )),
                parsed.looks,
            )),
        }
    }

    fn immediate(
        agent: AgentId,
        proposals: ProposalStore,
        planner: Box<dyn EditPlanner>,
        outcome: Outcome,
        max_looks: usize,
    ) -> Self {
        Self {
            agent,
            why: None,
            worker: None,
            immediate: Some((outcome, ResultClass::OtherError)),
            max_looks,
            looks_seen: 0,
            proposals,
            planner,
            pending_read: None,
            read_cache: BTreeMap::new(),
            planned_files: Vec::new(),
            planned_paths: Vec::new(),
            planned_bytes: 0,
            next_marker: 0,
        }
    }
}

impl LookScript for ComposeScript {
    fn next(&mut self, answer: Option<LookAnswer>) -> LookStep {
        if let Some((outcome, class)) = self.immediate.take() {
            return LookStep::Done { outcome, class };
        }
        if let Some(ans) = answer
            && let Some(step) = self.deliver_answer(ans)
        {
            return step;
        }
        loop {
            let msg = match self.worker.as_mut() {
                Some(worker) => worker.next_msg(),
                None => return self.stopped_step(None),
            };
            match msg {
                WorkerMsg::Look(req) => {
                    self.looks_seen = self.looks_seen.saturating_add(1);
                    match decode_look_named(&req.tool, &req.args) {
                        Ok(call) => {
                            self.pending_read = (call.tool == "read").then(|| call.subject.clone());
                            return LookStep::Look {
                                line: req.line,
                                call,
                            };
                        }
                        Err(why) => {
                            if let Some(worker) = self.worker.as_mut()
                                && worker
                                    .send_answer(&json!({"ok": false, "error": why}))
                                    .is_err()
                            {
                                return self.stopped_step(None);
                            }
                        }
                    }
                }
                WorkerMsg::Edit(req) => {
                    if let Some(step) = self.handle_edit(req.line, &req.args) {
                        return step;
                    }
                }
                other => return self.finish_msg(other),
            }
        }
    }

    fn stop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            worker.stop();
        }
    }
}

impl ComposeScript {
    fn deliver_answer(&mut self, ans: LookAnswer) -> Option<LookStep> {
        let pending = self.pending_read.take();
        if let (Some(path), LookAnswer::Ok { .. }) = (pending, &ans)
            && let Some(entry) = self.planner.snapshot_read(&path)
        {
            self.read_cache
                .entry(entry.canonical.clone())
                .or_insert(entry);
        }
        let Some(worker) = self.worker.as_mut() else {
            return Some(self.stopped_step(None));
        };
        let msg = match ans {
            LookAnswer::Ok {
                value_json, bytes, ..
            } => {
                let value: Json =
                    serde_json::from_str(&value_json).unwrap_or(Json::String(value_json));
                json!({"ok": true, "value": value, "bytes": bytes})
            }
            LookAnswer::Error(err) => json!({"ok": false, "error": err}),
            LookAnswer::Stopped(reason) => json!({"stop": true, "reason": reason}),
        };
        worker
            .send_answer(&msg)
            .err()
            .map(|_| self.stopped_step(None))
    }

    fn handle_edit(&mut self, line: u32, args: &Json) -> Option<LookStep> {
        let reply = match self
            .planner
            .plan_edit(args, &self.planned_paths, &self.read_cache)
        {
            Ok(files) => self.accept_planned(line, files),
            Err(why) => {
                let msg = if why.starts_with("line ") {
                    why
                } else {
                    format!("line {line}: {why}")
                };
                json!({"ok": false, "error": msg})
            }
        };
        let Some(worker) = self.worker.as_mut() else {
            return Some(self.stopped_step(None));
        };
        worker
            .send_answer(&reply)
            .err()
            .map(|_| self.stopped_step(None))
    }

    fn accept_planned(&mut self, line: u32, files: Vec<ProposedFile>) -> Json {
        let next_count = self.planned_files.len().saturating_add(files.len());
        if next_count > MAX_PROPOSAL_FILES {
            return json!({
                "ok": false,
                "error": format!(
                    "line {line}: proposal exceeds limit of {MAX_PROPOSAL_FILES} files"
                )
            });
        }
        let added_bytes: usize = files.iter().map(ProposedFile::payload_bytes).sum();
        let next_bytes = self.planned_bytes.saturating_add(added_bytes);
        if next_bytes > MAX_PROPOSAL_BYTES {
            return json!({
                "ok": false,
                "error": format!(
                    "line {line}: proposal exceeds {MAX_PROPOSAL_BYTES} byte cap"
                )
            });
        }
        for file in &files {
            self.planned_paths.extend(file.touched_paths());
        }
        self.planned_files.extend(files);
        self.planned_bytes = next_bytes;
        self.next_marker = self.next_marker.saturating_add(1);
        json!({"ok": true, "planned": self.next_marker})
    }

    fn finish_msg(&mut self, msg: WorkerMsg) -> LookStep {
        match msg {
            WorkerMsg::Done {
                looks, result_text, ..
            } => self.finish_done(looks, &result_text),
            WorkerMsg::Error {
                looks,
                line,
                message,
            } => {
                let word = if looks == 1 { "look" } else { "looks" };
                let prefix = if message.starts_with("line ") {
                    message
                } else {
                    format!("line {line}: {message}")
                };
                LookStep::Done {
                    outcome: error_outcome(format!(
                        "{prefix}\n{looks} {word}; nothing changed; nothing proposed"
                    )),
                    class: ResultClass::OtherError,
                }
            }
            WorkerMsg::Stopped { looks, reason } => {
                let count = if looks > 0 { looks } else { self.looks_seen };
                let text = format!(
                    "stopped after {count} of at most {} looks; nothing changed; nothing proposed ({reason})",
                    self.max_looks
                );
                LookStep::Done {
                    outcome: error_outcome(text),
                    class: ResultClass::OtherError,
                }
            }
            WorkerMsg::Look(_) | WorkerMsg::Edit(_) => self.stopped_step(None),
        }
    }

    fn finish_done(&mut self, looks: usize, result_text: &str) -> LookStep {
        let word = if looks == 1 { "look" } else { "looks" };
        let (text, source) = if self.planned_files.is_empty() {
            (
                format!(
                    "compose: {looks} {word}, nothing changed\n  result: {result_text}\nwhat the script read is not in your view"
                ),
                format!("compose:{looks}-looks"),
            )
        } else {
            let files = std::mem::take(&mut self.planned_files);
            let edited_paths = std::mem::take(&mut self.planned_paths);
            let read_only: Vec<ReadSnapshot> = self
                .read_cache
                .values()
                .filter(|e| !path_seen(&edited_paths, &e.canonical))
                .map(|e| ReadSnapshot {
                    path: e.path.clone(),
                    canonical: e.canonical.clone(),
                    digest: e.digest.clone(),
                })
                .collect();
            let proposed =
                self.proposals
                    .insert(self.agent, self.why.clone(), looks, files, read_only);
            let block = proposed.format_compose_summary();
            (
                format!(
                    "compose: {looks} {word}, nothing changed\n  result: {result_text}\n{block}\nwhat the script read is not in your view"
                ),
                format!("change:{}", proposed.id),
            )
        };
        LookStep::Done {
            outcome: Outcome {
                status: Status::Ok,
                text,
                receipt: Receipt {
                    record: None,
                    source: Some(source),
                    coverage: Coverage::Whole,
                    lines: None,
                },
                did: Vec::new(),
                pictures: Vec::new(),
            },
            class: ResultClass::Ok,
        }
    }

    fn stopped_step(&self, reason: Option<&str>) -> LookStep {
        let base = format!(
            "stopped after {} of at most {} looks; nothing changed; nothing proposed",
            self.looks_seen, self.max_looks
        );
        let text = match reason {
            Some(r) => format!("{base} ({r})"),
            None => base,
        };
        LookStep::Done {
            outcome: error_outcome(text),
            class: ResultClass::OtherError,
        }
    }
}

fn error_outcome(text: String) -> Outcome {
    Outcome {
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
        did: Vec::new(),
        pictures: Vec::new(),
    }
}
