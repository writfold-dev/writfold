//! Read-only session transcript printer for `writfold-agent show SESSION [--calls]`
//! (#920): reads directly from `journal::stream::StreamReader` without starting
//! an `Engine` or calling any `Model`, rendering prompts, text, calls, output,
//! refusals, and status as `--prompt` would have printed them.
use crate::journal::{
    Line, Refused,
    stream::{StreamItem, StreamReader},
    time,
};
use crate::theme::Theme;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use writfold_core::guard::Decision;
use writfold_harness::{
    engine::ended_word,
    event::{Event, View},
    id::{AgentId, CallId},
    tool::ResultClass,
};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{live::Composer, scene::Scene};

struct CallInfo {
    tool: String,
    subject: String,
    args: String,
    class: Option<ResultClass>,
    receipt: Option<String>,
}

struct Transcript {
    scene: Scene,
    calls: BTreeMap<CallId, CallInfo>,
    returned_calls: BTreeSet<CallId>,
    entries: Vec<Value>,
    status_line: Option<String>,
    earliest_at: Option<u64>,
    latest_at: Option<u64>,
    skipped_unknown: usize,
    seq_gaps: Vec<(u64, u64)>,
}

impl Transcript {
    fn new() -> Self {
        Self {
            scene: Scene::default(),
            calls: BTreeMap::new(),
            returned_calls: BTreeSet::new(),
            entries: Vec::new(),
            status_line: None,
            earliest_at: None,
            latest_at: None,
            skipped_unknown: 0,
            seq_gaps: Vec::new(),
        }
    }

    fn note_at(&mut self, at: Option<u64>) {
        if let Some(secs) = at {
            self.earliest_at = Some(self.earliest_at.map_or(secs, |prev| prev.min(secs)));
            self.latest_at = Some(self.latest_at.map_or(secs, |prev| prev.max(secs)));
        }
    }

    fn duration_s(&self) -> Option<u64> {
        self.earliest_at
            .zip(self.latest_at)
            .map(|(lo, hi)| hi.saturating_sub(lo))
    }

    fn step(&mut self, item: StreamItem, show_calls: bool) {
        match item {
            StreamItem::Skipped { .. } => {
                self.skipped_unknown = self.skipped_unknown.saturating_add(1);
            }
            StreamItem::Gap { expected, got } => self.seq_gaps.push((expected, got)),
            StreamItem::Live => {}
            StreamItem::Line {
                seq,
                at,
                class,
                line,
                ..
            } => {
                self.note_at(at);
                self.step_line(seq, at, class, *line, show_calls);
            }
        }
    }

    fn step_line(
        &mut self,
        seq: Option<u64>,
        at: Option<u64>,
        class: Option<ResultClass>,
        line: Line,
        show_calls: bool,
    ) {
        match line {
            Line::Applied(event) => self.step_event(seq, at, class, event, show_calls),
            Line::Intent {
                call,
                agent,
                tool,
                subject,
                args,
                ..
            } => {
                self.scene.apply(&View::CallStarted {
                    agent,
                    call,
                    tool: tool.clone(),
                    subject: subject.clone(),
                });
                if show_calls && !args.is_empty() {
                    self.scene.apply(&View::CallOutput {
                        call,
                        chunk: format!("args: {args}\n"),
                    });
                }
                self.entries.push(json!({
                    "kind": "call",
                    "seq": seq,
                    "call": call.0,
                    "agent": agent.0,
                    "tool": tool,
                    "subject": subject,
                    "args": args,
                }));
                self.calls.insert(
                    call,
                    CallInfo {
                        tool,
                        subject,
                        args,
                        class: None,
                        receipt: None,
                    },
                );
            }
            Line::OutOfRequests(allowance) => {
                self.status_line = Some(format!(
                    "status: ended: out of requests ({allowance}) · a prompt goes on"
                ));
            }
            Line::Given(given) => {
                if show_calls
                    && let Some(call) = given.call
                    && !self.returned_calls.contains(&call)
                {
                    let label = given.class.map_or("given", ResultClass::word);
                    self.scene.apply(&View::Notice {
                        agent: given.agent,
                        text: format!("call #{} ({label}): {}", call.0, given.said.trim_end()),
                    });
                }
            }
            _ => {}
        }
    }

    fn step_event(
        &mut self,
        seq: Option<u64>,
        at: Option<u64>,
        class: Option<ResultClass>,
        event: Event,
        show_calls: bool,
    ) {
        let at_str = at.map(time::format_utc);
        match event {
            Event::Prompt {
                agent,
                text,
                blocks,
            } => {
                self.scene.apply(&View::Prompt {
                    agent,
                    text: text.clone(),
                    places: Vec::new(),
                    blocks,
                });
                self.entries.push(json!({
                    "kind": "prompt",
                    "seq": seq,
                    "at": at_str,
                    "agent": agent.0,
                    "text": text,
                }));
            }
            Event::ModelText { agent, text } => {
                self.scene.apply(&View::Delta {
                    agent,
                    text: text.clone(),
                });
                self.entries.push(json!({
                    "kind": "text",
                    "seq": seq,
                    "agent": agent.0,
                    "text": text,
                }));
            }
            Event::ToolOutput { call, chunk } => {
                self.scene.apply(&View::CallOutput { call, chunk });
            }
            Event::ToolReturned { call, outcome } => {
                self.on_returned(seq, at_str, call, outcome, class, show_calls);
            }
            Event::Verdict {
                agent,
                site,
                call,
                verdict,
                ..
            } if verdict.decision == Decision::Deny => {
                self.on_denied_verdict(seq, agent, site, call, &verdict);
            }
            Event::SessionEnd { how } => {
                if self.status_line.is_none() {
                    let word = ended_word(how);
                    self.status_line = Some(format!("status: {word}"));
                }
            }
            Event::ModelDone { agent } if agent == AgentId::MAIN => {
                self.entries.push(json!({
                    "kind": "done",
                    "seq": seq,
                    "at": at_str,
                    "agent": agent.0,
                }));
            }
            _ => {}
        }
    }

    fn on_denied_verdict(
        &mut self,
        seq: Option<u64>,
        agent: AgentId,
        site: writfold_harness::site::Site,
        call: Option<CallId>,
        verdict: &writfold_harness::site::Verdict,
    ) {
        let head = call.and_then(|id| {
            self.calls
                .get(&id)
                .map(|c| (c.tool.clone(), c.subject.clone()))
        });
        self.scene.apply(&View::Refused {
            agent,
            site,
            call,
            head,
            reason: verdict.reason.clone(),
            fix: verdict.fix.clone(),
            parts: verdict.parts.as_deref().cloned(),
        });
        self.entries.push(json!({
            "kind": "refused",
            "seq": seq,
            "agent": agent.0,
            "site": site.name(),
            "call": call.map(|id| id.0),
            "reason": verdict.reason,
        }));
    }

    fn on_returned(
        &mut self,
        seq: Option<u64>,
        at_str: Option<String>,
        call: CallId,
        outcome: writfold_harness::tool::Outcome,
        class: Option<ResultClass>,
        show_calls: bool,
    ) {
        self.returned_calls.insert(call);
        let trailer = outcome.trailer();
        if show_calls {
            let mut receipt_line = format!("receipt: {trailer}");
            if let Some(c) = class {
                receipt_line.push_str(&format!(" class={}", c.word()));
            }
            receipt_line.push('\n');
            self.scene.apply(&View::CallOutput {
                call,
                chunk: receipt_line,
            });
        }
        self.scene.apply(&View::CallFinished {
            pictures: Vec::new(),
            call,
            status: outcome.status,
            trailer: trailer.clone(),
            did: outcome.did.clone(),
        });
        let (tool, subject, args) = match self.calls.get_mut(&call) {
            Some(entry) => {
                entry.class = class;
                entry.receipt = Some(trailer.clone());
                (
                    entry.tool.clone(),
                    entry.subject.clone(),
                    entry.args.clone(),
                )
            }
            None => (String::new(), String::new(), String::new()),
        };
        self.entries.push(json!({
            "kind": "returned",
            "seq": seq,
            "at": at_str,
            "call": call.0,
            "tool": tool,
            "subject": subject,
            "args": args,
            "receipt": trailer,
            "class": class.map(ResultClass::word),
        }));
    }
}

/// Print the transcript of the journal at `path` read-only (no engine, no model).
pub fn print(
    path: &Path,
    show_calls: bool,
    as_json: bool,
    out: &mut impl Write,
) -> Result<(), String> {
    let mut reader = StreamReader::open(path).map_err(describe_refused)?;
    let mut transcript = Transcript::new();
    for item in reader.read_past().map_err(describe_refused)? {
        transcript.step(item, show_calls);
    }
    let said = |why: std::io::Error| why.to_string();
    if as_json {
        let doc = json!({
            "contract": reader.contract(),
            "duration_s": transcript.duration_s(),
            "skipped_unknown": reader.skipped_unknown(),
            "seq_gaps": transcript.seq_gaps,
            "status": transcript.status_line,
            "entries": transcript.entries,
        });
        writeln!(out, "{doc}").map_err(said)?;
        return Ok(());
    }
    let theme = Theme::detect();
    let room = Room {
        width: 100,
        measure: theme.measure(),
        draw: Draw::Written,
    };
    let mut composer = Composer::default();
    let frame = composer.compose(&transcript.scene, room, 12);
    for line in frame.commit.into_iter().chain(frame.live) {
        crate::theme::write_line(out, &theme, line.text.trim_end()).map_err(said)?;
    }
    if show_calls {
        for (call, info) in &transcript.calls {
            let mut summary = format!("call #{}: {} {}", call.0, info.tool, info.subject);
            if !info.args.is_empty() {
                summary.push_str(&format!(" args={}", info.args));
            }
            if let Some(receipt) = &info.receipt {
                summary.push_str(&format!(" {receipt}"));
            }
            if let Some(c) = info.class {
                summary.push_str(&format!(" class={}", c.word()));
            }
            crate::theme::write_line(out, &theme, &summary).map_err(said)?;
        }
    }
    if let Some(status) = &transcript.status_line {
        crate::theme::write_line(out, &theme, status).map_err(said)?;
    }
    if let Some(secs) = transcript.duration_s() {
        crate::theme::write_line(
            out,
            &theme,
            &format!("duration: {}", time::format_duration(secs)),
        )
        .map_err(said)?;
    }
    if transcript.skipped_unknown > 0 {
        crate::theme::write_line(
            out,
            &theme,
            &format!("skipped unknown lines: {}", transcript.skipped_unknown),
        )
        .map_err(said)?;
    }
    Ok(())
}

fn describe_refused(why: Refused) -> String {
    match why {
        Refused::Damaged(line, why) => format!("journal damaged at line {line}: {why}"),
        other => other.to_string(),
    }
}
