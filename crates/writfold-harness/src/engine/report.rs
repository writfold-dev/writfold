//! What a parent reads when a child's turn ends (#527): how it ended, the
//! child's own last words exactly, and a manifest the host writes from what
//! it counted, never from the model. The claims it may make are the proved
//! kernel's (`native::receipt::{report, report_cut}`).
use crate::id::CallId;
use crate::standings::Reach;
use crate::tool::{Call, Coverage, Kind, Status};
use crate::turn::Ended;
use writfold_core::native::receipt::{self, End, Kept, Standing};
use writfold_core::native::stopped;

/// The most bytes of a report's text kept; the rest is retained.
pub const REPORT_LIMIT: usize = 16 * 1024;

/// How a call was released (#527): the line the journal keeps for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    /// Its result went to the model.
    Result(Status),
    /// A refusal went to the model in its place.
    Refused,
    /// It was running when the turn was stopped: its effect is unknown.
    Stopped,
    /// It was running when the turn was stopped and could not have changed
    /// anything (#972).
    Cut,
}

/// One call's release. The host journals one of these per call, and the
/// manifest of a child's report is folded from the journal's lines alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Release {
    pub agent: crate::id::AgentId,
    pub call: crate::id::CallId,
    pub kind: Kind,
    pub how: How,
}

/// What `releases` say about `agent`: the journal's count.
pub fn fold(releases: &[Release], agent: crate::id::AgentId) -> Tally {
    let mut tally = Tally::default();
    for release in releases.iter().filter(|release| release.agent == agent) {
        tally.apply(release);
    }
    tally
}

/// What the engine counted about one agent's calls.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tally {
    pub calls: u64,
    pub reads: u64,
    pub edits: u64,
    pub runs: u64,
    pub refused: u64,
    pub uncertain: u64,
}

/// One more of a count. A count saturates at `u64::MAX`: that is the spec,
/// not a wrap, and no journal is that long.
fn bump(count: u64) -> u64 {
    count.saturating_add(1)
}

impl Tally {
    /// Fold one release in: the journal's way of counting.
    pub fn apply(&mut self, release: &Release) {
        match release.how {
            How::Result(status) => self.result(release.kind, status),
            How::Refused => self.refuse(),
            How::Stopped => self.stop(true),
            How::Cut => self.stop(false),
        }
    }

    /// A call's result was released.
    pub(crate) fn result(&mut self, kind: Kind, status: Status) {
        self.calls = bump(self.calls);
        match kind {
            Kind::Read => self.reads = bump(self.reads),
            Kind::Write => self.edits = bump(self.edits),
            Kind::Shell => self.runs = bump(self.runs),
            Kind::Kb
            | Kind::Skill
            | Kind::Spawn
            | Kind::Mail
            | Kind::Deliver
            | Kind::Publish
            | Kind::Commit
            | Kind::Web
            | Kind::Ask
            | Kind::Report
            | Kind::Worktree
            | Kind::Push
            | Kind::Forward => {}
        }
        if status == Status::Lost {
            self.uncertain = bump(self.uncertain);
        }
    }

    /// A call was refused.
    pub(crate) fn refuse(&mut self) {
        self.calls = bump(self.calls);
        self.refused = bump(self.refused);
    }

    /// A call was running when the turn was stopped. `unsure`: whether it
    /// may have changed something.
    pub(crate) fn stop(&mut self, unsure: bool) {
        self.calls = bump(self.calls);
        if unsure {
            self.uncertain = bump(self.uncertain);
        }
    }
}

/// What a report waits to be made from: the journal's counts are not in yet.
#[derive(Debug)]
pub(crate) struct Counting {
    pub(crate) name: String,
    pub(crate) how: Ended,
    pub(crate) spent: bool,
    pub(crate) notes: Vec<String>,
    pub(crate) message: String,
    /// Why its model request failed, when that is how it ended.
    pub(crate) broke: Option<String>,
    pub(crate) requests: (u64, u64),
    pub(crate) tokens: u64,
    /// Where it ran and what it was granted (#1585).
    pub(crate) place: String,
}

/// Whether a call stopped while it ran may have changed something
/// (#972): the proved `native::stopped::uncertain`, over what the call
/// reaches for. The `kb` tool writes without asking to, so it may have.
pub(crate) fn unsettled(call: &Call, reached: &[Reach]) -> bool {
    let has = |wanted: Reach| reached.contains(&wanted);
    stopped::uncertain(
        call.kind == Kind::Kb || has(Reach::Change),
        has(Reach::Outside),
        has(Reach::Network) || has(Reach::Publish) || has(Reach::Deliver),
    )
}

impl super::Engine {
    /// Whether `call`, running now, would be uncertain if it were stopped
    /// (#972); a call the engine does not hold may have changed anything.
    pub fn may_have_changed(&self, call: CallId) -> bool {
        (self.agents.values().flat_map(|agent| &agent.calls))
            .find(|held| held.call.id == call)
            .is_none_or(|held| unsettled(&held.call, &self.reaches_of(&held.call)))
    }
}

/// What a report says of a call that was running when the turn was stopped.
pub(crate) fn stopped_note(call: &Call, uncertain: bool) -> String {
    let title = super::turns::title(&call.tool);
    let what = if uncertain {
        "was interrupted. Effects unknown. No result was recorded."
    } else {
        "was stopped. It could not write; only its output is unknown."
    };
    format!("{title}({}) {what}", call.subject)
}

/// Everything a report is made from.
pub(crate) struct Facts<'a> {
    pub name: &'a str,
    pub how: Ended,
    pub spent: bool,
    /// Lines about calls that were running when the turn was stopped.
    pub notes: &'a [String],
    /// The child's text after its last released result, exactly.
    pub message: &'a str,
    /// Why its model request failed, when that is how it ended.
    pub broke: Option<&'a str>,
    pub tally: Tally,
    pub requests: (u64, u64),
    pub tokens: u64,
    pub place: &'a str,
}

/// A rendered report and the lines cut from it, retained.
pub(crate) struct Report {
    pub text: String,
    pub rest: String,
    /// What the receipt of the child's return says.
    pub coverage: Coverage,
}

fn end_of(how: Ended, spent: bool) -> End {
    match how {
        Ended::Settled => End::Settled,
        Ended::Unsettled | Ended::Declined => End::Unsettled,
        Ended::Held => End::Held,
        Ended::Interrupted if spent => End::Spent,
        Ended::Interrupted => End::Stopped,
    }
}

fn first_line(end: End, how: Ended) -> &'static str {
    match end {
        End::Settled => "settled",
        End::Unsettled if how == Ended::Declined => "declined by a site",
        End::Unsettled => "ended with work owed",
        End::Held => "held: a record could not be written",
        End::Spent => "budget spent",
        End::Interrupted | End::Stopped => "stopped by the operator",
    }
}

fn tokens(count: u64) -> String {
    match count {
        0 => "unknown".to_owned(),
        1..=999 => count.to_string(),
        _ => format!(
            "{}.{}k",
            count.div_euclid(1000),
            count.rem_euclid(1000).div_euclid(100)
        ),
    }
}

/// The lines of `text` that fit `limit` bytes whole, and how many there are.
fn fit(text: &str, limit: usize) -> (u64, u64, usize) {
    let mut total = 0_u64;
    let mut kept = 0_u64;
    let mut bytes = 0_usize;
    let mut room = true;
    for line in text.split_inclusive('\n') {
        total = total.saturating_add(1);
        if room && bytes.saturating_add(line.len()) <= limit {
            kept = kept.saturating_add(1);
            bytes = bytes.saturating_add(line.len());
        } else {
            room = false;
        }
    }
    (total, kept, bytes)
}

pub(crate) fn render(facts: &Facts<'_>, limit: usize) -> Report {
    let end = end_of(facts.how, facts.spent);
    let (total, fits, bytes) = fit(facts.message, limit);
    let kept = receipt::report_cut(total, fits);
    let (shown, rest) = facts.message.split_at(bytes.min(facts.message.len()));
    let standing = match receipt::report(end) {
        Standing::Complete => "complete",
        Standing::Unknown => "unknown",
    };
    // The receipt's coverage, as the proved kernel says it: complete only
    // for a settled child, partial when the report was cut, else unknown.
    let coverage = match (kept, standing) {
        (Kept::Whole, "complete") => Coverage::Whole,
        (Kept::Partial(left), _) => Coverage::Partial { left },
        (Kept::Whole, _) => Coverage::Unknown,
    };
    // A failed request ends a turn as a stop does, and nobody stopped it.
    let mut text = match (end, facts.broke) {
        (End::Stopped, Some(why)) => format!("its model request failed: {why}"),
        _ => first_line(end, facts.how).to_owned(),
    };
    for note in facts.notes {
        text.push('\n');
        text.push_str(note);
    }
    if !shown.is_empty() {
        text.push('\n');
        text.push_str(shown);
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if !facts.place.is_empty() {
        text.push_str(facts.place);
        text.push('\n');
    }
    let tally = facts.tally;
    text.push_str(&format!(
        "# agent={} calls={} reads={} edits={} runs={} refused={} uncertain={} requests={}/{} tokens={}",
        facts.name,
        tally.calls,
        tally.reads,
        tally.edits,
        tally.runs,
        tally.refused,
        tally.uncertain,
        facts.requests.0,
        facts.requests.1,
        tokens(facts.tokens),
    ));
    Report {
        text,
        rest: rest.to_owned(),
        coverage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(how: Ended, message: &'a str) -> Facts<'a> {
        Facts {
            name: "reviewer",
            how,
            spent: false,
            notes: &[],
            message,
            broke: None,
            tally: Tally {
                calls: 14,
                reads: 9,
                edits: 0,
                runs: 2,
                refused: 1,
                uncertain: 0,
            },
            requests: (7, 20),
            tokens: 12_400,
            place: "",
        }
    }

    #[test]
    fn the_childs_words_are_exact_between_how_it_ended_and_the_manifest() {
        let said = "  Looks fine.\n\nTwo nits:\n- a\n- b";
        let got = render(&facts(Ended::Settled, said), REPORT_LIMIT).text;
        assert_eq!(
            got,
            format!(
                "settled\n{said}\n# agent=reviewer calls=14 reads=9 edits=0 runs=2 refused=1 uncertain=0 requests=7/20 tokens=12.4k"
            )
        );
    }

    #[test]
    fn only_a_settled_child_is_complete() {
        for (how, spent, first, coverage) in [
            (Ended::Settled, false, "settled", Coverage::Whole),
            (
                Ended::Unsettled,
                false,
                "ended with work owed",
                Coverage::Unknown,
            ),
            (
                Ended::Held,
                false,
                "held: a record could not be written",
                Coverage::Unknown,
            ),
            (
                Ended::Interrupted,
                false,
                "stopped by the operator",
                Coverage::Unknown,
            ),
            (Ended::Interrupted, true, "budget spent", Coverage::Unknown),
        ] {
            let mut given = facts(how, "x");
            given.spent = spent;
            let got = render(&given, REPORT_LIMIT);
            assert!(got.text.starts_with(first), "{}", got.text);
            assert_eq!(got.coverage, coverage, "{first}");
            assert!(!got.text.contains("# coverage"), "{}", got.text);
        }
    }

    #[test]
    fn a_long_report_is_cut_at_a_line_and_says_how_many_lines_were_left() {
        let message: String = (0..10).map(|n| format!("line {n}\n")).collect();
        // Room for exactly four whole lines (7 bytes each) and part of a fifth.
        let made = render(&facts(Ended::Settled, &message), 7 * 4 + 3);
        assert!(made.text.contains("line 3\n# agent="), "{}", made.text);
        assert!(!made.text.contains("line 4"), "{}", made.text);
        assert_eq!(made.coverage, Coverage::Partial { left: 6 });
        assert_eq!(
            made.rest,
            "line 4\nline 5\nline 6\nline 7\nline 8\nline 9\n"
        );
    }

    #[test]
    fn tokens_are_counted_or_unknown() {
        assert_eq!(tokens(0), "unknown");
        assert_eq!(tokens(870), "870");
        assert_eq!(tokens(12_400), "12.4k");
    }
}
