//! Data model for `writfold-agent show` fleet counters (#1843).
use std::collections::BTreeMap;
use writfold_harness::event::Used;

/// Answered requests and provider-reported tokens for an agent or group.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AgentUsage {
    pub requests: usize,
    pub input: Option<u64>,
    pub cached: Option<u64>,
    pub output: Option<u64>,
}

impl AgentUsage {
    pub(super) fn add_used(&mut self, used: &Used) {
        self.requests = self.requests.saturating_add(1);
        add_opt(&mut self.input, used.input);
        add_opt(&mut self.cached, used.cached);
        add_opt(&mut self.output, used.output);
    }

    pub(super) fn add_usage(&mut self, other: &Self) {
        self.requests = self.requests.saturating_add(other.requests);
        add_opt(&mut self.input, other.input);
        add_opt(&mut self.cached, other.cached);
        add_opt(&mut self.output, other.output);
    }
}

pub(super) fn add_opt(target: &mut Option<u64>, value: Option<u64>) {
    if let Some(v) = value {
        *target = Some(target.unwrap_or(0).saturating_add(v));
    }
}

/// Byte breakdown of a child's first request from what the journal holds.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FirstRequestParts {
    pub instructions_bytes: Option<u64>,
    pub profile_rows_bytes: usize,
    pub notes_bytes: usize,
    pub task_bytes: usize,
    pub mail_bytes: usize,
    pub first_input_tokens: Option<u64>,
}

impl FirstRequestParts {
    pub fn total_journaled_bytes(&self) -> usize {
        self.profile_rows_bytes
            .saturating_add(self.notes_bytes)
            .saturating_add(self.task_bytes)
            .saturating_add(self.mail_bytes)
    }
}

/// Per-child counters folded from the journal.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChildCounters {
    pub agent: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub turns: usize,
    pub calls: usize,
    pub usage: AgentUsage,
    pub first_request: FirstRequestParts,
    pub read_bytes: usize,
    pub report_bytes: usize,
    pub wait_ms: Option<u64>,
    pub wait_s: Option<u64>,
    pub ended: Option<String>,
}

/// Mail counters across the session.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Messages {
    pub sent: usize,
    pub delivered: usize,
    pub returned: usize,
    pub refused: usize,
}

/// Parent wait timing beside slowest and quickest child.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WaitTiming {
    pub parent_wait_ms: Option<u64>,
    pub slowest_child_ms: Option<u64>,
    pub quickest_child_ms: Option<u64>,
    pub parent_wait_s: Option<u64>,
    pub slowest_child_s: Option<u64>,
    pub quickest_child_s: Option<u64>,
}

/// Complete fleet counter report for one session journal.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Report {
    pub versions: Vec<String>,
    pub children_started: usize,
    pub child_turns: usize,
    pub children_few_calls: usize,
    pub children_continued: usize,
    pub continuations: usize,
    pub parent: AgentUsage,
    pub children_usage: AgentUsage,
    pub total: AgentUsage,
    pub children: Vec<ChildCounters>,
    pub reread_after_report: Vec<String>,
    pub messages: Messages,
    pub wait: WaitTiming,
    pub spawns_refused: BTreeMap<String, usize>,
    pub results_lost: usize,
    pub parent_lost: usize,
    pub children_lost: usize,
    /// Total wall-clock session duration from journal `at` timestamps (#920).
    pub duration_s: Option<u64>,
    /// Count of unknown optional lines skipped under the journal contract (#1406).
    pub skipped_unknown: usize,
}

#[derive(Default)]
pub(super) struct ChildStats {
    pub started: usize,
    pub turns: usize,
    pub few_calls: usize,
    pub continued: usize,
    pub continuations: usize,
}

pub(super) fn fold_first_request(
    parts: &mut FirstRequestParts,
    released: &[writfold_harness::event::Released],
) {
    use writfold_harness::event::Released;
    for item in released {
        match item {
            Released::Start { rows, at } => {
                let len = rows.get(*at).map_or(0, |(_, text)| text.len());
                parts.profile_rows_bytes = parts.profile_rows_bytes.saturating_add(len);
            }
            Released::Note { text, .. } => {
                parts.notes_bytes = parts.notes_bytes.saturating_add(text.len());
            }
            Released::Prompt { text, .. } => parts.task_bytes = text.len(),
            Released::Mail { text, .. } => {
                parts.mail_bytes = parts.mail_bytes.saturating_add(text.len());
            }
            _ => {}
        }
    }
}

pub(super) fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().trim().to_owned()
}

fn is_path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')
}

/// Whether `report` names `path` as a standalone path token.
pub(crate) fn mentions_path(report: &str, path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut rest = report;
    while let Some(idx) = rest.find(path) {
        let before_ok = rest[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !is_path_char(c));
        let after = &rest[idx + path.len()..];
        let after_ok = after.chars().next().is_none_or(|c| !is_path_char(c));
        if before_ok && after_ok {
            return true;
        }
        let step = rest[idx..].chars().next().map_or(1, char::len_utf8);
        rest = &rest[idx + step..];
    }
    false
}

pub(super) struct ChildTrack {
    pub counters: ChildCounters,
    pub seen_first_request: bool,
    pub started_ms: Option<u64>,
    pub last_text: String,
}

impl ChildTrack {
    pub(super) fn new(agent: writfold_harness::id::AgentId) -> Self {
        Self {
            counters: ChildCounters {
                agent: agent.0,
                name: format!("agent:{}", agent.0),
                ..ChildCounters::default()
            },
            seen_first_request: false,
            started_ms: None,
            last_text: String::new(),
        }
    }
}

pub(super) fn summarize_children(
    map: BTreeMap<writfold_harness::id::AgentId, ChildTrack>,
    parent_wait: (Option<u64>, Option<u64>),
) -> (Vec<ChildCounters>, AgentUsage, WaitTiming, ChildStats) {
    let mut usage = AgentUsage::default();
    let mut children = Vec::new();
    let mut stats = ChildStats::default();
    let mut ms_vals = Vec::new();
    let mut s_vals = Vec::new();
    for (_, mut track) in map {
        if track.counters.report_bytes == 0 && !track.last_text.is_empty() {
            track.counters.report_bytes = track.last_text.len();
        }
        let c = track.counters;
        if c.turns > 0 {
            stats.started = stats.started.saturating_add(1);
            stats.turns = stats.turns.saturating_add(c.turns);
            if c.calls <= 2 {
                stats.few_calls = stats.few_calls.saturating_add(1);
            }
            if c.turns > 1 {
                stats.continued = stats.continued.saturating_add(1);
                stats.continuations = stats
                    .continuations
                    .saturating_add(c.turns.saturating_sub(1));
            }
        }
        usage.add_usage(&c.usage);
        ms_vals.extend(c.wait_ms);
        s_vals.extend(c.wait_s);
        children.push(c);
    }
    (
        children,
        usage,
        build_wait(parent_wait, &ms_vals, &s_vals),
        stats,
    )
}

pub(super) fn build_wait(
    (parent_wait_ms, parent_wait_s): (Option<u64>, Option<u64>),
    ms_vals: &[u64],
    s_vals: &[u64],
) -> WaitTiming {
    WaitTiming {
        parent_wait_ms,
        slowest_child_ms: ms_vals.iter().copied().max(),
        quickest_child_ms: ms_vals.iter().copied().min(),
        parent_wait_s,
        slowest_child_s: s_vals.iter().copied().max(),
        quickest_child_s: s_vals.iter().copied().min(),
    }
}
