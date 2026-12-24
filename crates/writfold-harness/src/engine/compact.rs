//! Compaction (#457): the main agent's context is cut only between turns.
//! The adapter first counts what a cut would drop, so a cut of nothing
//! touches nothing. Then `pre-compact` may refuse (it writes the checkpoint
//! draft and cuts the ledger); then the model is asked for a summary of the
//! part that goes, and a summary that cannot be had stops nothing (#854);
//! then `post-compact` names the rows that must be put back; then the
//! adapter cuts its conversation
//! with the proved `native::compact::plan`, which refuses while a call is
//! open and when the rows owed do not fit. Only a cut that was made
//! releases the rows with the next request, so a refused cut leaves the
//! conversation and the model's context as they were.
use super::Engine;
use crate::{
    event::{Command, Compacted, Cut, Digest, Event, Released, View, Weight},
    id::{AgentId, Consult},
    site::{Injection, Site, Verdict},
};
use writfold_core::{guard::Decision, native::turn::Phase};

/// A compaction in progress.
#[derive(Debug)]
pub(crate) struct Compacting {
    /// The site being waited on, its consult and its deadline; none once
    /// the cut was asked of the model.
    pub asked: Option<(Site, Consult, u64)>,
    /// The rows `post-compact` named, released only after the cut.
    pub rows: Vec<Injection>,
    /// The operator's words for the summary, when they asked for the cut.
    pub words: Option<String>,
    /// How many of the newest items the adapter keeps.
    pub keep: usize,
    /// The summary, or why there is none.
    pub summary: Result<String, String>,
}

fn notice(text: &str) -> Command {
    Command::Show(View::Notice {
        agent: AgentId::MAIN,
        text: text.to_owned(),
    })
}

impl Engine {
    /// The steps of a compaction that no site answers.
    pub(crate) fn compaction(&mut self, step: Event, out: &mut Vec<Command>) {
        if let Event::Compact { asked } = step {
            self.compact(asked, out);
        } else if let Event::Weighed { agent, weight } = step {
            self.weighed(agent, weight, out);
        } else if let Event::Digested { agent, digest } = step {
            self.digested(agent, digest, out);
        }
    }

    /// The edge asks for a compaction.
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
        self.compacting = Some(Compacting {
            asked: None,
            rows: Vec::new(),
            words,
            keep: 0,
            summary: Err("it was not asked for".to_owned()),
        });
        out.push(Command::Weigh { agent });
    }

    /// The adapter said what a cut would drop. A cut nobody asked for that
    /// would drop nothing is not worth a line after every turn.
    fn weighed(&mut self, agent: AgentId, weight: Option<Weight>, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        let why = match weight {
            Some(weight) if weight.dropped > 0 => {
                active.keep = weight.keep;
                self.compact_site(Site::PreCompact, out);
                return;
            }
            Some(_) => "there is nothing to drop yet: nothing was cut",
            None => "this model keeps no conversation to cut: nothing was cut",
        };
        if self.compacting.take().is_some_and(|c| c.words.is_some()) {
            out.push(Command::Show(View::Notice {
                agent,
                text: why.to_owned(),
            }));
        }
    }

    /// The summary came, or did not. A request that was sent is counted, and
    /// says nothing of what the context holds.
    fn digested(&mut self, agent: AgentId, digest: Digest, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        active.summary = digest.text;
        if let Some(used) = digest.used {
            self.asked_aside(agent, used, out);
        }
        self.compact_site(Site::PostCompact, out);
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
                self.ask_summary(out);
            } else {
                self.compacting = None;
                self.compact_refused(site, verdict, out);
            }
            return true;
        }
        // The tasks that run are put back with the rows, as a skill is.
        let running = self.running_row(AgentId::MAIN);
        let owed = (verdict.injected.iter().chain(&running))
            .map(|row| row.text.len())
            .sum();
        let Some(active) = self.compacting.as_mut() else {
            return true;
        };
        active.asked = None;
        active.rows = verdict.injected.clone();
        active.rows.extend(running);
        out.push(Command::Cut {
            agent: AgentId::MAIN,
            keep: active.keep,
            owed,
            summary: active.summary.as_ref().ok().cloned(),
        });
        true
    }

    fn ask_summary(&mut self, out: &mut Vec<Command>) {
        let Some(active) = self.compacting.as_mut() else {
            return;
        };
        active.asked = None;
        out.push(notice(
            "cutting the context: the model is writing a summary of what is dropped; esc cuts without one",
        ));
        out.push(Command::Digest {
            agent: AgentId::MAIN,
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
                let was = (self.agents.get_mut(&agent)).and_then(|state| state.context.take());
                let cut = Compacted {
                    asked: active.words.is_some(),
                    dropped,
                    kept,
                    prompts,
                    rows: active.rows.iter().map(|row| row.source.clone()).collect(),
                    summary: active.summary.map(|text| text.chars().count()),
                    was,
                };
                self.put_back(agent, &active.rows, out);
                out.push(Command::Show(View::Compacted { agent, cut }));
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
            self.compacting = None;
            self.compact_refused(site, &Verdict::expired(site), out);
        }
    }
}
