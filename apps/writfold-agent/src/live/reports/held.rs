//! What the operator's files say of reports, and which drafts `held` posts
//! without a box (#892): those this session made that no earlier look saw.
use super::{Reports, What};
use crate::{live::Live, session::Where, standings};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::State;
use writfold_kb::report::{self, Record};

/// How often an idle session looks for a new draft.
const EVERY: Duration = Duration::from_millis(500);

/// The standing of `report`, the deny list and the tracker.
#[derive(Clone, Debug)]
pub struct Rules {
    pub standing: Standing,
    pub said: standings::Reports,
}

impl Rules {
    /// The session's, read at its start: a file that cannot be read has
    /// already refused it, so what is left is the default, which asks.
    fn of(at: &Where) -> Self {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        Rules {
            standing: crate::session::standings(at).map_or(Standing::Ask, |s| s.report),
            said: standings::reports(home.as_deref()).unwrap_or_default(),
        }
    }
}

/// The drafts seen so far, under `held`.
pub(super) struct Held {
    pub(super) rules: Rules,
    session: String,
    drafts: Option<report::Drafts>,
    seen: BTreeSet<String>,
    looked: Instant,
}

/// Whether `record` is a draft `session` made.
fn made_by(record: &Record, session: &str) -> bool {
    record.state == State::Draft
        && (record.seen.first()).is_some_and(|seen| seen.session.as_deref() == Some(session))
}

impl Held {
    pub(super) fn new(at: &Where) -> Self {
        let rules = Rules::of(at);
        let drafts = (rules.standing == Standing::Held)
            .then(|| report::drafts_at(&at.kb, &at.cwd).ok())
            .flatten();
        let seen = (drafts.iter())
            .flat_map(report::Drafts::all)
            .map(|record| record.id)
            .collect();
        Held {
            rules,
            session: at.session.clone(),
            drafts,
            seen,
            looked: Instant::now(),
        }
    }

    /// The drafts made since the last look, each once.
    fn fresh(&mut self) -> Vec<String> {
        let Some(drafts) = &self.drafts else {
            return Vec::new();
        };
        let mut fresh = Vec::new();
        for record in drafts.all() {
            if !self.seen.contains(&record.id) {
                if made_by(&record, &self.session) {
                    fresh.push(record.id.clone());
                }
                self.seen.insert(record.id);
            }
        }
        fresh
    }
}

impl Reports {
    /// When no turn runs, ask for what `held` posts.
    pub(super) fn held(&mut self, live: &Live, busy: bool) {
        if busy || self.held.looked.elapsed() < EVERY {
            return;
        }
        self.held.looked = Instant::now();
        for id in self.held.fresh() {
            self.ask(live, What::Held { id });
        }
    }
}
