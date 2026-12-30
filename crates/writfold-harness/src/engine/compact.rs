//! Compaction (#457, #1588): between turns (on request or at turn end) and
//! inside a turn before a request leaves when the proved
//! `native::compact::before` says to try. The adapter first counts what a
//! cut would drop (after releasing unsent rows into the conversation inside
//! a turn, keeping at least those unsent rows); a forced try at the second
//! mark asks `pre-compact` only when the weighing says the cut makes room
//! (`CreditSpared`). Each summary carries its cut's [`CutId`] so a late
//! answer after an interrupt changes neither the next cut nor a charge
//! (`SummaryIsOwn`). Only a cut that was made releases the rows with the
//! next request.
mod mid;
pub(crate) use mid::State;
pub use mid::{COMPACT_GAP, PICTURE_TOKENS};

use super::Engine;
use crate::{
    event::{Command, Compacted, Cut, Digest, Event, Released, View, Weight},
    id::{AgentId, Consult, CutId},
    site::{Injection, Site, Verdict},
};
use mid::{MidTurn, makes_room};
use writfold_core::{guard::Decision, native::turn::Phase};

/// A compaction in progress.
#[derive(Debug)]
pub(crate) struct Compacting {
    /// Identity of this cut attempt, echoed on its summary request/reply.
    pub id: CutId,
    /// The site being waited on, its consult and its deadline; none once
    /// the cut was asked of the model.
    pub asked: Option<(Site, Consult, u64)>,
    /// True while waiting for `Event::Digested` matching `id`.
    pub awaiting_digest: bool,
    /// The rows `post-compact` named, released only after the cut.
    pub rows: Vec<Injection>,
    /// Total byte length of `rows` passed to `Command::Cut`.
    pub owed: usize,
    /// The operator's words for the summary, when they asked for the cut.
    pub words: Option<String>,
    /// How many of the newest items the adapter keeps.
    pub keep: usize,
    /// The summary, or why there is none.
    pub summary: Result<String, String>,
    /// Set when this cut was started inside a turn before a waiting request.
    pub inside: Option<MidTurn>,
}

pub(super) fn notice(text: &str) -> Command {
    Command::Show(View::Notice {
        agent: AgentId::MAIN,
        text: text.to_owned(),
    })
}

impl Engine {
    /// Whether a compaction is in progress.
    pub fn compacting(&self) -> bool {
        self.compacting.is_some()
    }

    /// The steps of a compaction that no site answers.
    pub(crate) fn compaction(&mut self, step: Event, out: &mut Vec<Command>) {
        if let Event::Compact { asked } = step {
            self.compact(asked, out);
        } else if let Event::Weighed { agent, weight } = step {
            self.weighed(agent, weight, out);
        } else if let Event::Digested { agent, cut, digest } = step {
            self.digested(agent, cut, digest, out);
        }
    }

    /// The edge asks for a compaction between turns.
    fn compact(&mut self, words: Option<String>, out: &mut Vec<Command>) {
        let agent = AgentId::MAIN;
        if self.compacting.is_some() {
            out.push(notice("a compaction is already in progress"));
            return;
        }
        if self.phase(agent) != Some(Phase::Idle) {
            out.push(notice(
                "the context is cut only between turns: nothing was cut",
            ));
            return;
        }
        self.compact.since = 0;
        let id = self.compact.fresh_cut();
        self.compacting = Some(Compacting {
            id,
            asked: None,
            awaiting_digest: false,
            rows: Vec::new(),
            owed: 0,
            words,
            keep: 0,
            summary: Err("it was not asked for".to_owned()),
            inside: None,
        });
        out.push(Command::Weigh {
            agent,
            released: Vec::new(),
        });
    }

    /// The adapter said what a cut would drop. Inside a turn, a forced try
    /// at the second mark asks `pre-compact` only when the cut would make
    /// room (`CreditSpared`).
    fn weighed(&mut self, agent: AgentId, weight: Option<Weight>, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        let inside = active.inside;
        let why = match weight {
            Some(weight) if weight.dropped > 0 => {
                let hard = self.limits.compact.1;
                if let Some(mid) = inside
                    && mid.forced
                    && !makes_room(weight, mid, hard, self.compact.no_room_owed)
                {
                    self.compacting = None;
                    self.note_mid_skip(
                        "a cut would not take the context under the second mark",
                        mid,
                        out,
                    );
                    self.resume_held_request(out);
                    return;
                }
                active.keep = weight.keep;
                self.compact_site(Site::PreCompact, out);
                return;
            }
            Some(_) => "there is nothing to drop yet",
            None => "this model keeps no conversation to cut",
        };
        let Some(active) = self.compacting.take() else {
            return;
        };
        if let Some(mid) = active.inside {
            self.note_mid_skip(why, mid, out);
            self.resume_held_request(out);
        } else if active.words.is_some() {
            out.push(Command::Show(View::Notice {
                agent,
                text: format!("{why}: nothing was cut"),
            }));
        }
    }

    /// The summary came, or did not. Ignored unless it names the cut waiting
    /// on it (`SummaryIsOwn`).
    fn digested(&mut self, agent: AgentId, cut: CutId, digest: Digest, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        let legacy = self.replaying && cut == CutId(0);
        if !active.awaiting_digest || (!legacy && active.id != cut) {
            return;
        }
        active.awaiting_digest = false;
        active.summary.clone_from(&digest.text);
        self.asked_aside(agent, &digest, out);
        self.compact_site(Site::PostCompact, out);
    }

    pub(super) fn compact_site(&mut self, site: Site, out: &mut Vec<Command>) {
        let consult = self.fresh();
        let deadline_ms = self.now_ms().saturating_add(site.deadline_ms());
        if let Some(active) = self.compacting.as_mut() {
            active.asked = Some((site, consult, deadline_ms));
        }
        out.push(Command::Consult {
            agent: AgentId::MAIN,
            site,
            consult,
            call: None,
            outcome: None,
            said: None,
            deadline_ms,
        });
    }

    /// A compaction site answered. `false` when `consult` is not its wait.
    pub(crate) fn compact_verdict(
        &mut self,
        site: Site,
        consult: Consult,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) -> bool {
        let waiting = self.compacting.as_ref().and_then(|c| c.asked);
        if waiting.map(|(asked, id, _)| (asked, id)) != Some((site, consult)) {
            return false;
        }
        if site == Site::PreCompact {
            if verdict.decision == Decision::Pass {
                self.after_pre_compact(out);
            } else {
                let inside = self.compacting.take().and_then(|c| c.inside);
                if let Some(mid) = inside {
                    self.note_mid_skip(&verdict.reason, mid, out);
                    self.resume_held_request(out);
                } else {
                    self.compact_refused(site, verdict, out);
                }
            }
            return true;
        }
        let owed = verdict.injected.iter().map(|row| row.text.len()).sum();
        let Some(active) = self.compacting.as_mut() else {
            return true;
        };
        active.asked = None;
        active.owed = owed;
        active.rows = verdict.injected.clone();
        out.push(Command::Cut {
            agent: AgentId::MAIN,
            keep: active.keep,
            owed,
            summary: active.summary.as_ref().ok().cloned(),
            inside: active.inside.is_some(),
        });
        true
    }

    pub(super) fn ask_summary(&mut self, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        active.asked = None;
        active.awaiting_digest = true;
        out.push(notice(
            "cutting the context: the model is writing a summary of what is dropped; esc cuts without one",
        ));
        out.push(Command::Digest {
            agent: AgentId::MAIN,
            cut: active.id,
            keep: active.keep,
            words: active.words.clone().unwrap_or_default(),
        });
    }

    fn compact_refused(&self, site: Site, verdict: &Verdict, out: &mut Vec<Command>) {
        out.push(Command::Show(View::Refused {
            agent: AgentId::MAIN,
            call: None,
            site,
            reason: verdict.reason.clone(),
            fix: verdict.fix.clone(),
            head: None,
            parts: None,
        }));
    }

    /// The adapter answered the cut.
    pub(crate) fn cut_done(&mut self, agent: AgentId, cut: Cut, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.take() else {
            return;
        };
        let words = match cut {
            Cut::Done {
                dropped,
                kept,
                prompts,
            } => {
                self.compact.no_room_owed = None;
                self.compact.last_skip = None;
                let was = (self.agents.get_mut(&agent)).and_then(|state| {
                    state.life.pending_picture_tokens = 0;
                    state.context.take()
                });
                let cut = Compacted {
                    asked: active.words.is_some(),
                    inside: active.inside.is_some(),
                    dropped,
                    kept,
                    prompts,
                    rows: active.rows.iter().map(|row| row.source.clone()).collect(),
                    summary: active.summary.map(|text| text.chars().count()),
                    was,
                    estimated: active.inside.map_or(0, |mid| mid.added),
                };
                self.put_back(agent, &active.rows, out);
                out.push(Command::Show(View::Compacted { agent, cut }));
                if active.inside.is_some() {
                    self.resume_held_request(out);
                }
                return;
            }
            Cut::Open => {
                "a call is open: nothing was cut; your next message closes it, then /compact"
            }
            Cut::Tiny => {
                self.compact.no_room_owed = Some(active.owed);
                "the rows that must be put back do not fit the room left: nothing was cut and nothing was dropped"
            }
            Cut::Parted => {
                "the conversation has a result without its call: nothing was cut and nothing was dropped"
            }
            Cut::Unsupported => "this model keeps no conversation to cut: nothing was cut",
        };
        if let Some(mid) = active.inside {
            self.note_mid_skip(words, mid, out);
            self.resume_held_request(out);
        } else {
            out.push(Command::Show(View::Notice {
                agent,
                text: format!("compaction stopped: {words}"),
            }));
        }
    }

    /// The cut was made: every required row goes out with the next request.
    fn put_back(&mut self, agent: AgentId, rows: &[Injection], out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        for row in rows {
            state.released.push(Released::Note {
                source: row.source.clone(),
                text: row.text.clone(),
            });
            out.push(Command::Show(View::Injected {
                agent,
                source: row.source.clone(),
                text: row.text.clone(),
            }));
        }
    }

    /// A compaction site past its deadline is undecided: refused, shown,
    /// and nothing is cut.
    pub(crate) fn expire_compaction(&mut self, out: &mut Vec<Command>) {
        let late = self
            .compacting
            .as_ref()
            .and_then(|c| c.asked)
            .filter(|(_, _, at)| *at <= self.now_ms());
        if let Some((site, _, _)) = late {
            let verdict = Verdict::expired(site);
            let inside = self.compacting.take().and_then(|c| c.inside);
            if let Some(mid) = inside {
                self.note_mid_skip(&verdict.reason, mid, out);
                self.resume_held_request(out);
            } else {
                self.compact_refused(site, &verdict, out);
            }
        }
    }
}
