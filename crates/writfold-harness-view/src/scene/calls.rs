//! A call's block: it starts, its output streams in, it returns.
use super::{Block, BlockKind, Refusal, Scene, block, called, escape};
use crate::drawn::{command, drawn, drawn_parts};
use crate::layout::fold::one_line;
use writfold_harness::{
    did::Did,
    engine::UNCERTAIN,
    event::View,
    id::{AgentId, CallId},
    site::Site,
    tool::Status,
};

/// Internal marker on `Block.tail` for picture summary rows followed by `\0`
/// and the raw receipt trailer (#1577).
pub(crate) const PICTURE_PREFIX: &str = "\x1e";

/// Dispatch call-lifecycle views onto `scene` without adding inherent methods.
pub(super) fn apply_call_view(scene: &mut Scene, view: &View) {
    match view {
        View::CallStarted {
            agent,
            call,
            tool,
            subject,
        } => scene.started(*agent, *call, &escape(tool), &command(subject)),
        View::CallOutput { call, chunk } => scene.output(*call, chunk),
        View::CallFinished {
            call,
            status,
            trailer,
            did,
            pictures,
        } => scene.finished(*call, *status, trailer, did, pictures),
        _ => {}
    }
}

/// Render a `View::Injected` host block for picture taken-out or `@` attached
/// rows (`TAKEN_OUT_SOURCE` / `ATTACHED_SOURCE`), keeping `Scene`'s method
/// count within its structural budget.
pub(super) fn picture_host_row(
    scene: &mut Scene,
    agent: AgentId,
    source: &str,
    text: &str,
) -> bool {
    if source != writfold_harness::tool::picture::TAKEN_OUT_SOURCE
        && source != writfold_harness::tool::picture::ATTACHED_SOURCE
        && source != writfold_harness::tool::withhold::WITHHELD_SOURCE
    {
        return false;
    }
    let (head, body) = match text.split_once('\n') {
        Some((head, body)) => (head, body),
        None => (text, ""),
    };
    let mut fresh = block(agent, BlockKind::Host, drawn(head), false);
    if !body.is_empty() {
        fresh.body = body.lines().map(drawn).collect::<Vec<_>>().join("\n");
        fresh.lines = fresh.body.split('\n').count();
    }
    scene.push(fresh);
    true
}

/// After how many seconds a running call says how long it has taken.
pub const RUNS_LONG: u64 = 3;

/// How the trailer starts of a call that was closed as uncertain and that a
/// resume reconciled (#1539); the receipt its gate filed follows.
pub const RECONCILED: &str =
    "# reconciled: the turn was interrupted while this call ran; its gate filed ";

/// The trailer of a call that was closed as uncertain and whose attempt the
/// operator recorded as failed (#1542).
pub const ABANDONED: &str =
    "# abandoned: the turn was interrupted while this call ran; its attempt was recorded as failed";

/// The trailer of an uncertain call the operator cleared.
pub const CLEARED: &str = "# cleared: the operator looked at what it may have changed";

/// A call that ended without an outcome and may have changed something.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unsure {
    pub call: CallId,
    /// Its tool and subject, as its block heads them.
    pub head: String,
    /// It was counted in an earlier sitting.
    pub earlier: bool,
}

impl Scene {
    pub(super) fn call(&mut self, call: CallId) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|block| block.call == Some(call))
    }

    pub(super) fn started(&mut self, agent: AgentId, call: CallId, tool: &str, subject: &str) {
        let mut fresh = block(agent, BlockKind::Call, called(tool, subject), true);
        fresh.call = Some(call);
        fresh.answer = self.answers.take(call);
        self.push(fresh);
        if matches!(tool, "kb" | "run") {
            self.ran.insert(call);
        }
        self.status(agent, self.at_work(agent), true);
    }

    /// The time now, for the agents and for the calls that run (#871): whether a call's row of
    /// how long it has taken is a new one.
    pub fn clock(&mut self, now_ms: u64) -> bool {
        let mut moved = self.agents_second().is_some_and(|at| at <= now_ms);
        self.time_agents(now_ms);
        let running = |block: &&mut Block| block.open && block.kind == BlockKind::Call;
        for block in self.blocks.iter_mut().filter(running) {
            let (since, prev) = *block.ran.get_or_insert((now_ms, 0));
            let ran = now_ms.saturating_sub(since).div_euclid(1_000);
            if ran != prev {
                block.ran = Some((since, ran));
                block.rev = block.rev.wrapping_add(1);
                moved |= ran >= RUNS_LONG;
            }
        }
        moved
    }

    /// When a row of how long a call or an agent has taken is another one.
    pub fn next_second(&self) -> Option<u64> {
        let running = |block: &&Block| block.open && block.kind == BlockKind::Call;
        let due = |block: &Block| {
            let (since, ran_s) = block.ran?;
            let ran = ran_s.saturating_add(1).max(RUNS_LONG);
            Some(since.saturating_add(ran.saturating_mul(1_000)))
        };
        let calls = self.blocks.iter().filter(running).filter_map(due);
        calls.chain(self.agents_second()).min()
    }

    pub(super) fn output(&mut self, call: CallId, chunk: &str) {
        if let Some(block) = self.call(call) {
            // Whole rows, with or without the last line end.
            let chunk = chunk.strip_suffix('\n').unwrap_or(chunk);
            if block.head.starts_with("Compose(")
                && let Some(looks) = chunk.strip_prefix("compose: ")
                && (looks.ends_with(" look") || looks.ends_with(" looks"))
            {
                block.head = format!("Compose({looks})");
                block.rev = block.rev.wrapping_add(1);
                return;
            }
            let rows = match block.head.starts_with("Edit(") {
                true => crate::drawn::edit(chunk),
                false => crate::drawn::output(chunk),
            };
            block.body.push_str(&rows);
            block.body.push('\n');
            block.lines = block.lines.saturating_add(rows.split('\n').count());
            block.rev = block.rev.wrapping_add(1);
        }
    }

    /// A resume reconciled `call` to `receipt` (#1539): it leaves the count
    /// of uncertain calls, and its block says what its gate filed.
    pub(super) fn reconciled(&mut self, call: CallId, receipt: &str) {
        self.settle(call, format!("{RECONCILED}{}", escape(receipt)));
    }

    /// `call` is settled, with the trailer that says how: it leaves the
    /// count of uncertain calls, now and when it is closed.
    pub(super) fn settle(&mut self, call: CallId, tail: String) {
        self.uncertain.retain(|one| one.call != call);
        if let Some(block) = self.call(call).filter(|block| block.tail == UNCERTAIN) {
            block.tail.clone_from(&tail);
            block.rev = block.rev.wrapping_add(1);
        }
        self.settled.insert(call, tail);
    }

    pub(super) fn finished(
        &mut self,
        call: CallId,
        status: Status,
        trailer: &str,
        did: &[Did],
        pictures: &[writfold_harness::tool::Picture],
    ) {
        // Closed as uncertain after it was settled: it stays settled.
        let settled = (self.settled.get(&call).cloned()).filter(|_| trailer == UNCERTAIN);
        let trailer = settled.as_deref().unwrap_or(trailer);
        if trailer == UNCERTAIN {
            let head = self.call(call).map(|block| block.head.clone());
            self.uncertain.push(Unsure {
                call,
                head: head.map_or_else(String::new, |head| one_line(&head)),
                earlier: false,
            });
        }
        if self.ran.remove(&call) {
            self.ends = self.ends.wrapping_add(1);
        }
        if let Some(block) = self.call(call) {
            let drawn_trailer = crate::drawn::drawn(trailer);
            block.failed = status != Status::Ok || did.iter().any(|did| did.failed());
            block.tail = if !pictures.is_empty() && !block.failed {
                let rec = writfold_harness::tool::Receipt::parse(trailer).and_then(|r| r.record);
                let rows: Vec<String> = pictures
                    .iter()
                    .map(|p| crate::drawn::drawn(&p.summary_row(rec.as_deref())))
                    .collect();
                format!("{PICTURE_PREFIX}{}\0{drawn_trailer}", rows.join("\n"))
            } else {
                drawn_trailer
            };
            block.did = did.to_vec();
            block.open = false;
            block.rev = block.rev.wrapping_add(1);
            let skill = (block.head.strip_prefix("Skill("))
                .and_then(|rest| rest.strip_suffix(')'))
                .filter(|_| status == Status::Ok)
                .map(str::to_owned);
            let agent = block.agent;
            self.holds(agent, skill.as_deref());
            // What the agent does now: another call of the batch, or it
            // waits for the model.
            if self.working(agent) {
                self.status(agent, self.at_work(agent), true);
            }
        }
    }

    /// How many turns and `kb` and `run` calls have ended: what a read
    /// of the run is owed after.
    pub fn settled(&self) -> u64 {
        self.ends
    }

    /// A refusal as the engine shows it.
    pub(super) fn refused_view(&mut self, view: &View) {
        let View::Refused {
            agent,
            site,
            reason,
            fix,
            head,
            parts,
            call,
        } = view
        else {
            return;
        };
        let mut parts = parts.clone();
        if *site == Site::Stop && !self.count_early(*agent, parts.as_mut()) {
            return;
        }
        let shown = Refusal {
            site: site.name().to_owned(),
            reason: crate::drawn::whole(reason),
            fix: fix.as_deref().map(drawn),
            head: (head.as_ref()).map(|(tool, subject)| called(&escape(tool), &command(subject))),
            parts: parts.map(drawn_parts),
        };
        self.refused(*agent, *site, *call, shown);
    }

    /// A refusal: a stop's is what the turn still owes.
    fn refused(&mut self, agent: AgentId, site: Site, call: Option<CallId>, shown: Refusal) {
        let goal = (shown.parts.as_ref())
            .is_some_and(|parts| parts.rule.as_deref() == Some(crate::goal::REFUSAL));
        if site == Site::Stop && !goal {
            self.owed.retain(|(who, _)| *who != agent);
            let owes = shown.parts.as_ref().and_then(|parts| parts.owes.clone());
            // The next step is short; what is owed is whole in the refusal.
            let what = shown.fix.clone().or(owes);
            let what = what.unwrap_or_else(|| shown.reason.clone());
            self.owed.push((agent, what));
        }
        let mut fresh = block(agent, BlockKind::Refusal, String::new(), false);
        fresh.refusal = Some(shown);
        fresh.answer = call.and_then(|call| self.answers.take(call));
        self.push(fresh);
    }
}
