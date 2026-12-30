//! Pure journal counter folding for `writfold-agent show` (#1843).
use super::model::{
    AgentUsage, ChildTrack, Report, add_opt, first_line, fold_first_request, mentions_path,
    summarize_children,
};
use super::stream::StreamState;
use crate::journal::{Line, Read, fate::Fate};
use crate::read_address::{Address, resolve};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use writfold_harness::{
    engine::{Engine, ended_word, report::How},
    event::{Command, Event, Released, Reply, Used, View},
    id::{AgentId, CallId},
    tool::{Kind, Status},
    turn::Ended,
};

/// Full session fold shared by `show` (#1843) and `wait` (#1082).
#[derive(Clone, Debug, Default)]
pub struct SessionFold {
    pub report: Report,
    /// Append-only transcript rows in journal order (`wait --after ROW`).
    pub rows: Vec<String>,
    /// Each `fate` journal line together with its 0-based index in `rows`.
    pub fates: Vec<(usize, Fate)>,
    /// How `main`'s latest turn ended, if it has ended.
    pub ended: Option<Ended>,
}

struct State {
    engine: Engine,
    instructions_bytes: Option<u64>,
    now_ms: Option<u64>,
    parent_spawn_ms: Option<u64>,
    parent_waiting_spawn: bool,
    parent_wait_ms: Option<u64>,
    parent_wait_s: Option<u64>,
    parent: AgentUsage,
    children: BTreeMap<AgentId, ChildTrack>,
    intents: BTreeMap<CallId, (AgentId, String)>,
    ended_children: VecDeque<AgentId>,
    spawn_to_child: BTreeMap<CallId, AgentId>,
    refused_spawn_calls: BTreeMap<CallId, String>,
    unread_spawn_refusals: Vec<String>,
    given_by_call: BTreeMap<CallId, String>,
    reports: Vec<String>,
    reread: BTreeSet<String>,
    parent_lost: usize,
    children_lost: usize,
    stream: StreamState,
}

impl State {
    fn new() -> Self {
        Self {
            engine: Engine::new().0.with_digest(crate::digest::of),
            instructions_bytes: None,
            now_ms: None,
            parent_spawn_ms: None,
            parent_waiting_spawn: false,
            parent_wait_ms: None,
            parent_wait_s: None,
            parent: AgentUsage::default(),
            children: BTreeMap::new(),
            intents: BTreeMap::new(),
            ended_children: VecDeque::new(),
            spawn_to_child: BTreeMap::new(),
            refused_spawn_calls: BTreeMap::new(),
            unread_spawn_refusals: Vec::new(),
            given_by_call: BTreeMap::new(),
            reports: Vec::new(),
            reread: BTreeSet::new(),
            parent_lost: 0,
            children_lost: 0,
            stream: StreamState::default(),
        }
    }

    fn child_mut(&mut self, agent: AgentId) -> &mut ChildTrack {
        self.children
            .entry(agent)
            .or_insert_with(|| ChildTrack::new(agent))
    }

    fn step_row(&mut self, row: &Line) {
        match row {
            Line::Intent {
                call, agent, tool, ..
            } => {
                self.intents.insert(*call, (*agent, tool.clone()));
            }
            Line::Released(release) => self.on_released_line(*release),
            Line::Given(given) => self.on_given_line(given),
            Line::Applied(event) => self.on_applied(event),
            Line::Fate(fate) => self.stream.on_fate(fate),
            Line::Report(_)
            | Line::Stood(_)
            | Line::Reconciled { .. }
            | Line::Abandoned { .. }
            | Line::OutOfRequests(_)
            | Line::Goal(_)
            | Line::Cleared { .. }
            | Line::ChangeOpen(_)
            | Line::ChangeClosed { .. } => {}
        }
    }

    fn on_released_line(&mut self, release: writfold_harness::engine::report::Release) {
        if release.how == How::Result(Status::Lost) {
            if release.agent == AgentId::MAIN {
                self.parent_lost = self.parent_lost.saturating_add(1);
            } else {
                self.children_lost = self.children_lost.saturating_add(1);
            }
        }
        if release.kind == Kind::Spawn
            && matches!(release.how, How::Refused | How::Result(Status::Error))
            && !self.spawn_to_child.contains_key(&release.call)
        {
            let reason = self
                .given_by_call
                .get(&release.call)
                .map(|s| first_line(s))
                .unwrap_or_else(|| "refused".to_owned());
            self.refused_spawn_calls
                .entry(release.call)
                .or_insert(reason);
        }
    }

    fn on_given_line(&mut self, given: &crate::journal::given::Given) {
        let Some(call) = given.call else { return };
        self.given_by_call.insert(call, given.said.clone());
        if let Some(entry) = self.refused_spawn_calls.get_mut(&call)
            && *entry == "refused"
            && !given.said.is_empty()
        {
            *entry = first_line(&given.said);
        }
        if let Some(&child_id) = self.spawn_to_child.get(&call) {
            let track = self.child_mut(child_id);
            if track.counters.report_bytes == 0 && !given.said.is_empty() {
                track.counters.report_bytes = given.said.len();
                self.reports.push(given.said.clone());
            }
        }
    }

    fn on_applied(&mut self, event: &Event) {
        self.observe_event(event);
        for command in self.engine.step(event.clone()) {
            self.on_command(command);
        }
    }

    fn observe_event(&mut self, event: &Event) {
        if let Some((agent, Reply::Answered { used, .. })) = Reply::of(event) {
            self.on_usage(agent, &used);
        }
        match event {
            Event::Tick { now_ms } | Event::TickBeside { now_ms, .. } => {
                self.now_ms = Some(*now_ms);
            }
            Event::Instructions(told) => {
                self.instructions_bytes = Some(told.files.iter().map(|f| f.bytes).sum());
            }
            Event::Prompt { agent, .. } if *agent == AgentId::MAIN => {
                self.stream.ended = None;
            }
            Event::SessionEnd { how: Some(how) } => {
                self.stream.ended = Some(*how);
            }
            Event::ModelText { agent, text } if *agent != AgentId::MAIN => {
                self.child_mut(*agent).last_text.push_str(text);
            }
            Event::ModelCall {
                agent,
                tool,
                subject,
                ..
            } => self.on_model_call(*agent, tool, subject),
            Event::ModelCalls { agent, calls } => self.on_model_calls(*agent, calls),
            Event::ToolReturned { call, outcome } => {
                if let Some((agent, tool)) = self.intents.get(call).cloned()
                    && agent != AgentId::MAIN
                    && tool == "read"
                {
                    let track = self.child_mut(agent);
                    track.counters.read_bytes =
                        track.counters.read_bytes.saturating_add(outcome.text.len());
                }
            }
            _ => {}
        }
    }

    fn on_model_calls(&mut self, agent: AgentId, calls: &[writfold_harness::event::Wanted]) {
        for call in calls {
            self.on_model_call(agent, &call.tool, &call.subject);
            if call.kind == Kind::Spawn && call.unread {
                let why = match &call.wants {
                    Some(Err(reason)) => first_line(reason),
                    _ => "unread spawn".to_owned(),
                };
                self.unread_spawn_refusals.push(why);
            }
        }
    }

    fn on_usage(&mut self, agent: AgentId, used: &Used) {
        if agent == AgentId::MAIN {
            self.parent.add_used(used);
            if self.parent_waiting_spawn {
                add_opt(&mut self.parent_wait_s, used.after);
                self.parent_waiting_spawn = false;
            }
            return;
        }
        let track = self.child_mut(agent);
        track.counters.usage.add_used(used);
        if track.counters.first_request.first_input_tokens.is_none() {
            track.counters.first_request.first_input_tokens = used.input;
        }
        add_opt(&mut track.counters.wait_s, used.after);
    }

    fn on_model_call(&mut self, agent: AgentId, tool: &str, subject: &str) {
        if agent != AgentId::MAIN {
            let track = self.child_mut(agent);
            track.counters.calls = track.counters.calls.saturating_add(1);
            return;
        }
        if tool == "read"
            && matches!(resolve(subject), Ok(Address::File(_)))
            && self
                .reports
                .iter()
                .any(|report| mentions_path(report, subject))
        {
            self.reread.insert(subject.to_owned());
        }
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Show(view) => self.on_view(view),
            Command::Release(release) => {
                if release.kind == Kind::Spawn
                    && release.how == How::Result(Status::Ok)
                    && let Some(child_id) = self.ended_children.pop_front()
                {
                    self.spawn_to_child.insert(release.call, child_id);
                }
            }
            Command::Request { agent, released } => self.on_request(agent, &released),
            _ => {}
        }
    }

    fn on_view(&mut self, view: View) {
        self.stream.on_view(&view);
        match view {
            View::AgentAdded {
                agent,
                parent,
                name,
            } if agent != AgentId::MAIN => self.on_child_added(agent, parent, name),
            View::Prompt { agent, text, .. } if agent != AgentId::MAIN => {
                let track = self.child_mut(agent);
                track.counters.turns = track.counters.turns.saturating_add(1);
                if track.counters.first_request.task_bytes == 0 {
                    track.counters.first_request.task_bytes = text.len();
                }
            }
            View::TurnEnded { agent, how } if agent != AgentId::MAIN => {
                let now = self.now_ms;
                let track = self.child_mut(agent);
                track.counters.ended = Some(ended_word(Some(how)).to_owned());
                if let (Some(start), Some(end)) = (track.started_ms, now) {
                    track.counters.wait_ms = Some(end.saturating_sub(start));
                }
                self.ended_children.push_back(agent);
            }
            View::MailQueued { .. } => {
                self.stream.messages.sent = self.stream.messages.sent.saturating_add(1);
            }
            View::MailDelivered { .. } => {
                self.stream.messages.delivered = self.stream.messages.delivered.saturating_add(1);
            }
            View::MailBounced { .. } => {
                self.stream.messages.returned = self.stream.messages.returned.saturating_add(1);
            }
            View::MailRefused { .. } => {
                self.stream.messages.refused = self.stream.messages.refused.saturating_add(1);
            }
            View::Refused {
                call: Some(call),
                reason,
                head: Some((tool, _)),
                ..
            } if tool == "spawn" => {
                self.refused_spawn_calls.insert(call, first_line(&reason));
            }
            _ => {}
        }
    }

    fn on_child_added(&mut self, agent: AgentId, parent: Option<AgentId>, name: String) {
        let now = self.now_ms;
        let track = self.child_mut(agent);
        track.counters.parent = parent.map(|p| p.0);
        track.counters.name = name;
        track.started_ms = now;
        if parent == Some(AgentId::MAIN) {
            self.parent_spawn_ms = self.parent_spawn_ms.or(now);
            self.parent_waiting_spawn = true;
        }
    }

    fn on_request(&mut self, agent: AgentId, released: &[Released]) {
        if agent != AgentId::MAIN {
            let instructions = self.instructions_bytes;
            let track = self.child_mut(agent);
            if !track.seen_first_request {
                track.seen_first_request = true;
                track.counters.first_request.instructions_bytes = instructions;
                fold_first_request(&mut track.counters.first_request, released);
            }
            return;
        }
        for item in released {
            let Released::Result { call, outcome } = item else {
                continue;
            };
            if outcome.status == Status::Error && outcome.text.starts_with("not started:") {
                self.refused_spawn_calls
                    .insert(*call, first_line(&outcome.text));
            } else if let Some(&child_id) = self.spawn_to_child.get(call) {
                let track = self.child_mut(child_id);
                track.counters.report_bytes = outcome.text.len();
                self.reports.push(outcome.text.clone());
                if let (Some(start), Some(now)) = (self.parent_spawn_ms, self.now_ms) {
                    add_opt(&mut self.parent_wait_ms, Some(now.saturating_sub(start)));
                    self.parent_spawn_ms = None;
                }
            }
        }
    }

    fn finish(self, read: &Read) -> SessionFold {
        let (children, children_usage, wait, stats) =
            summarize_children(self.children, (self.parent_wait_ms, self.parent_wait_s));
        let mut total = self.parent.clone();
        total.add_usage(&children_usage);
        let mut spawns_refused: BTreeMap<String, usize> = BTreeMap::new();
        for reason in self
            .refused_spawn_calls
            .into_values()
            .chain(self.unread_spawn_refusals)
        {
            let count = spawns_refused.entry(reason).or_default();
            *count = count.saturating_add(1);
        }
        let report = Report {
            versions: crate::journal::stamp::said(&read.builds),
            children_started: stats.started,
            child_turns: stats.turns,
            children_few_calls: stats.few_calls,
            children_continued: stats.continued,
            continuations: stats.continuations,
            parent: self.parent,
            children_usage,
            total,
            children,
            reread_after_report: self.reread.into_iter().collect(),
            messages: self.stream.messages,
            wait,
            spawns_refused,
            results_lost: self.parent_lost.saturating_add(self.children_lost),
            parent_lost: self.parent_lost,
            children_lost: self.children_lost,
        };
        SessionFold {
            report,
            rows: self.stream.rows,
            fates: self.stream.fates,
            ended: self.stream.ended,
        }
    }
}

/// Fold all `#1843` fleet counters and `#1082` transcript rows from a journal.
pub fn fold_session(read: &Read) -> SessionFold {
    let mut state = State::new();
    for row in &read.rows {
        state.step_row(row);
    }
    state.finish(read)
}

/// Fold all `#1843` fleet counters from a read journal.
pub fn fold(read: &Read) -> Report {
    fold_session(read).report
}
