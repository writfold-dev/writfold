//! Compaction (#457): the main agent's context is cut only between turns.
//! `pre-compact` is asked first and may refuse (it writes the checkpoint
//! draft and cuts the ledger); then `post-compact`, which names the rows
//! that must be put back; then the model's adapter cuts its conversation
//! with the proved `native::compact::plan`, which refuses while a call is
//! open and when the rows owed do not fit. Only a cut that was made
//! releases the rows with the next request, so a refused cut leaves the
//! conversation and the model's context as they were.
use super::Engine;
use crate::{
    event::{Command, Cut, Released, View},
    id::{AgentId, Consult},
    site::{Injection, Site, Verdict},
};
use writfold_core::{guard::Decision, native::turn::Phase};

/// How many of the newest items a cut keeps, in the model's own items.
pub const KEEP_ITEMS: usize = 8;

/// A compaction in progress.
#[derive(Debug)]
pub(crate) struct Compacting {
    /// The site being waited on, its consult and its deadline; none once
    /// the cut was asked of the model.
    pub asked: Option<(Site, Consult, u64)>,
    /// The rows `post-compact` named, released only after the cut.
    pub rows: Vec<Injection>,
}

impl Engine {
    /// The edge asks for a compaction.
    pub(crate) fn compact(&mut self, out: &mut Vec<Command>) {
        let main = AgentId::MAIN;
        let notice = |text: &str| {
            Command::Show(View::Notice {
                agent: main,
                text: text.to_owned(),
            })
        };
        if self.compacting.is_some() {
            out.push(notice("a compaction is already in progress"));
            return;
        }
        if self.phase(main) != Some(Phase::Idle) {
            out.push(notice(
                "the context is cut only between turns: nothing was cut",
            ));
            return;
        }
        self.compacting = Some(Compacting {
            asked: None,
            rows: Vec::new(),
        });
        self.compact_site(Site::PreCompact, out);
    }

    fn compact_site(&mut self, site: Site, out: &mut Vec<Command>) {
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
                self.compact_site(Site::PostCompact, out);
            } else {
                self.compacting = None;
                self.compact_refused(site, verdict, out);
            }
            return true;
        }
        let owed = verdict.injected.iter().map(|row| row.text.len()).sum();
        if let Some(active) = self.compacting.as_mut() {
            active.asked = None;
            active.rows = verdict.injected.clone();
        }
        out.push(Command::Cut {
            agent: AgentId::MAIN,
            keep: KEEP_ITEMS,
            owed,
        });
        true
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
            Cut::Done { dropped, kept } => {
                if let Some(state) = self.agents.get_mut(&agent) {
                    state.context = None;
                }
                self.put_back(agent, &active.rows, (dropped, kept), out);
                return;
            }
            Cut::Open => "a call is open: nothing was cut",
            Cut::Tiny => {
                "the rows that must be put back do not fit the room left: nothing was cut and nothing was dropped"
            }
            Cut::Unsupported => "this model keeps no conversation to cut: nothing was cut",
        };
        out.push(Command::Show(View::Notice {
            agent,
            text: format!("compaction stopped: {words}"),
        }));
    }

    /// The cut was made: every required row goes out with the next request.
    fn put_back(
        &mut self,
        agent: AgentId,
        rows: &[Injection],
        (dropped, kept): (usize, usize),
        out: &mut Vec<Command>,
    ) {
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
        out.push(Command::Show(View::Compacted {
            agent,
            dropped,
            kept,
            rows: rows.len(),
        }));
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
            self.compacting = None;
            self.compact_refused(site, &Verdict::expired(site), out);
        }
    }
}
