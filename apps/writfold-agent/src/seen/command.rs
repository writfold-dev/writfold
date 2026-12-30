//! Command-observed view renewal, multi-file change journal hooks, and
//! shell attribution bookkeeping on [`Seen`] (#1584, #1736, #1740).
use super::{AgentView, Entry, LostWhy, Record, Seen, Shell, Stat, stat_of};
use std::path::{Path, PathBuf};
use writfold_core::native::change::{Held, observed_saw, renew_observed};
use writfold_harness::id::{AgentId, CallId};

impl Seen {
    /// Startup recovery found a file holding the new bytes of a cut-off
    /// change (#1736): gives `agent` the view the call would have given it.
    pub fn recovered_new(&self, agent: AgentId, file: &Path, digest: Vec<u8>, whole: bool) {
        let stat = stat_of(file);
        if let Ok(mut state) = self.0.lock() {
            let generation = state.generation.get(file).copied().unwrap_or(0);
            state.views.insert(
                (agent, file.to_path_buf()),
                Entry::Had(Record {
                    digest,
                    generation,
                    whole,
                    own_look: true,
                    stat,
                    covered: Vec::new(),
                }),
            );
        }
    }

    /// Renew `agent`'s view of `file` after `agent`'s own command changed
    /// it (#1584, #1740), using the proved `native::change::renew_observed`.
    /// Bumps `file`'s generation first; another writer's views stay stale.
    /// If `moved_while_hashing`, marks `agent`'s view `Lost` instead of renewing.
    pub fn renew_by_command(
        &self,
        agent: AgentId,
        file: &Path,
        before_stat: Option<Stat>,
        new_digest: Option<Vec<u8>>,
        after_stat: Option<Stat>,
        moved_while_hashing: bool,
    ) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        let path = file.to_path_buf();
        let old_gen = state.generation.get(&path).copied().unwrap_or(0);
        let new_gen = old_gen.saturating_add(1);
        state.generation.insert(path.clone(), new_gen);

        let current_view = match state.views.get(&(agent, path.clone())) {
            Some(Entry::Had(rec)) => AgentView::Had(rec.clone()),
            Some(Entry::Lost(why)) => AgentView::Lost(*why),
            Some(Entry::Cleared) => AgentView::None,
            None => match state.lost_all.get(&agent) {
                Some(why) => AgentView::Lost(*why),
                None => AgentView::None,
            },
        };
        let (held, matched_before, own_look) = match &current_view {
            AgentView::None => (Held::None, true, false),
            AgentView::Lost(_) => (Held::Lost, false, false),
            AgentView::Had(rec) => {
                let held = if rec.whole {
                    Held::Whole(rec.generation)
                } else {
                    Held::Named(rec.generation)
                };
                let matched = before_stat.is_some() && rec.stat == before_stat;
                (held, matched, rec.own_look)
            }
        };
        let next = renew_observed(held, old_gen, matched_before, new_gen);
        if next == Held::Named(new_gen) {
            if moved_while_hashing {
                state
                    .views
                    .insert((agent, path), Entry::Lost(LostWhy::Unreadable));
            } else if let Some(digest) = new_digest {
                // `observed_saw` is always false: command-observed renewal never
                // grants a whole view or witnesses a `saw:` requirement (#1740).
                let whole = observed_saw(next, true, false);
                state.views.insert(
                    (agent, path),
                    Entry::Had(Record {
                        digest,
                        generation: new_gen,
                        whole,
                        own_look,
                        stat: after_stat,
                        covered: Vec::new(),
                    }),
                );
            }
        }
    }

    /// Attach the session's journal log so multi-file `edit` calls write
    /// `change_open` before their first write and `change_closed` after
    /// their last (#1736).
    pub fn attach_journal(&self, log: crate::journal::log::Log) {
        if let Ok(mut state) = self.0.lock() {
            state.journal = Some(log);
        }
    }

    /// Write a synced `change_open` journal line before a multi-file change's
    /// first write (#1736).
    pub fn journal_change_open(
        &self,
        open: &crate::journal::change::OpenChange,
    ) -> Result<(), String> {
        let log = self
            .0
            .lock()
            .map_err(|_| "seen record lock poisoned".to_owned())?
            .journal
            .clone();
        if let Some(log) = log {
            log.open_change(open)?;
        }
        Ok(())
    }

    /// Write a synced `change_closed` journal line after a multi-file change
    /// finishes or stops (#1736).
    pub fn journal_change_closed(&self, call: CallId) -> Result<(), String> {
        let log = self
            .0
            .lock()
            .map_err(|_| "seen record lock poisoned".to_owned())?
            .journal
            .clone();
        if let Some(log) = log {
            log.close_change(call)?;
        }
        Ok(())
    }

    /// A shell `call` was admitted with the ledger `from` bytes long.
    pub fn shell_admitted(&self, call: CallId, from: u64) {
        if let Ok(mut state) = self.0.lock() {
            state.shell.insert(call, Shell { from, ended: None });
        }
    }

    /// The shell `call` ended, and the harness attributed `files` to it.
    pub fn shell_ended(&self, call: CallId, files: Option<Vec<PathBuf>>) {
        if let Ok(mut state) = self.0.lock() {
            state.shell.entry(call).or_default().ended = Some(files);
        }
    }

    /// The shell `call` changed `changed` (relative to `tree`).
    pub fn shell_changed(&self, call: CallId, (tree, changed): (&Path, &[PathBuf]), exact: bool) {
        self.shell_ended(
            call,
            exact.then(|| changed.iter().map(|p| tree.join(p)).collect()),
        );
    }

    /// What a shell `call` was admitted at and attributed, once it ended.
    pub fn shell_taken(&self, call: CallId) -> Option<(u64, Option<Vec<PathBuf>>)> {
        let mut state = self.0.lock().ok()?;
        let done = state.shell.remove(&call)?;
        Some((done.from, done.ended?))
    }

    #[cfg(test)]
    pub fn poison_for_test(&self) {
        let copy = self.clone();
        let _ = std::thread::spawn(move || {
            let _guard = copy.0.lock();
            #[expect(
                clippy::panic,
                reason = "intentional panic on a helper thread to poison the mutex in a test"
            )]
            {
                panic!("intentional poison for lost-view test");
            }
        })
        .join();
    }
}
