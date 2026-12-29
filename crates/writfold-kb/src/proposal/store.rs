//! The two places a proposal lives, read as one queue (#1780).
//!
//! - **Local:** `<git dir>/writfold/proposals/<id>.json`, untracked and
//!   lost with the clone (used by `--local` and alias proposals).
//! - **Tracked:** `<KB root>/.writfold/proposals/`:
//!   - `<id>.json`: the call only (`writfold-proposal/1`)
//!   - `<id>.by-<8hex>.json`: one proposing act (`writfold-proposal-act/1`)
//!   - `<id>.settled-<8hex>.json`: one settlement (`writfold-proposal-settled/1`)
//!
//! Legacy `<id>-<session8>.json` files are still read as call + act.
use super::records::{ActRecord, Settlement, settlement_counts, valid_suffix};
use super::types::{ActFile, Copy, Pending, SavedTracked, Settled, Store};
use super::{Proposal, Saved, read, save_json_at, valid_id};
use crate::author::Stamp;
use crate::error::Result;
use crate::workspace::Workspace;
use crate::write::Probe;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The tracked store, relative to the KB root.
pub const TRACKED_DIR: &str = ".writfold/proposals";
/// Legacy marker that makes tracked the default (`.writfold/kb.toml`
/// `proposals = "tracked"` is the primary setting).
pub const MARKER: &str = ".tracked";

/// Both stores of one KB.
#[derive(Clone, Debug)]
pub struct Stores {
    /// The KB root, for reading `.writfold/kb.toml` (`proposals = "tracked"`).
    pub kb_root: PathBuf,
    /// The local state directory (`<git dir>/writfold`).
    pub state: PathBuf,
    /// `<KB root>/.writfold/proposals`.
    pub tracked: PathBuf,
}

#[derive(Default)]
struct Bucket {
    copies: Vec<Copy>,
    acts: Vec<ActFile>,
    settlements: Vec<(PathBuf, Settlement)>,
}

impl Stores {
    /// The stores of a KB under Git; `None` outside Git.
    pub fn of(ws: &Workspace) -> Option<Self> {
        Some(Self {
            kb_root: ws.root.clone(),
            state: super::state_of(ws)?,
            tracked: ws.root.join(TRACKED_DIR),
        })
    }

    /// Whether `propose` writes to the tracked store without a flag.
    pub fn tracked_by_default(&self) -> bool {
        self.tracked.join(MARKER).is_file()
            || crate::write::commit::proposals_tracked_at(&self.kb_root)
    }

    pub fn tracked_call_file(&self, id: &str) -> PathBuf {
        self.tracked.join(format!("{id}.json"))
    }

    pub fn tracked_act_file(&self, act: &ActRecord) -> PathBuf {
        self.tracked
            .join(format!("{}.by-{}.json", act.id, act.digest8()))
    }

    pub fn tracked_settled_file(&self, s: &Settlement) -> PathBuf {
        self.tracked
            .join(format!("{}.settled-{}.json", s.id, s.digest8()))
    }

    fn buckets(&self) -> BTreeMap<String, Bucket> {
        let mut map: BTreeMap<String, Bucket> = BTreeMap::new();
        for p in super::all(&self.state) {
            if let Ok(file) = super::path(&self.state, &p.id) {
                let entry = map.entry(p.id.clone()).or_default();
                entry.acts.push(act_from_copy(Store::Local, &file, &p));
                entry.copies.push(Copy {
                    store: Store::Local,
                    file,
                    proposal: p,
                });
            }
        }
        self.scan_tracked(&mut map);
        map
    }

    fn scan_tracked(&self, map: &mut BTreeMap<String, Bucket>) {
        let Ok(entries) = std::fs::read_dir(&self.tracked) else {
            return;
        };
        for file in entries.flatten().map(|e| e.path()) {
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(stem) = name
                .strip_suffix(".json")
                .filter(|_| !name.starts_with('.'))
                .map(str::to_owned)
            else {
                continue;
            };
            ingest_tracked(map, file, &stem);
        }
    }

    /// Every pending (unsettled) proposal, oldest first, then by ID.
    pub fn pending(&self) -> Vec<Pending> {
        let policy = crate::author::policy::kb_policy(&self.kb_root);
        let mut out = Vec::new();
        for (_, mut bucket) in self.buckets() {
            if bucket.copies.is_empty() {
                continue;
            }
            sort_bucket(&mut bucket);
            let act_recs: Vec<ActRecord> = bucket.acts.iter().map(|a| a.act.clone()).collect();
            if bucket
                .settlements
                .iter()
                .any(|(_, s)| settlement_counts(&policy, &act_recs, s))
            {
                continue;
            }
            let proposal = merged_proposal(&bucket);
            out.push(Pending {
                proposal,
                copies: bucket.copies,
                acts: bucket.acts,
            });
        }
        out.sort_by(|a, b| {
            a.proposal
                .created
                .cmp(&b.proposal.created)
                .then_with(|| a.proposal.id.cmp(&b.proposal.id))
        });
        out
    }

    /// One pending proposal by ID (malformed ID is a usage error).
    pub fn find(&self, id: &str) -> Result<Option<Pending>> {
        super::path(&self.state, id)?;
        Ok(self.pending().into_iter().find(|p| p.proposal.id == id))
    }

    /// One settled proposal by ID, when it holds a valid settlement record.
    pub fn find_settled(&self, id: &str) -> Result<Option<Settled>> {
        super::path(&self.state, id)?;
        let policy = crate::author::policy::kb_policy(&self.kb_root);
        let Some(mut bucket) = self.buckets().remove(id) else {
            return Ok(None);
        };
        if bucket.copies.is_empty() {
            return Ok(None);
        }
        sort_bucket(&mut bucket);
        let proposal = merged_proposal(&bucket);
        let act_recs: Vec<ActRecord> = bucket.acts.iter().map(|a| a.act.clone()).collect();
        let Some((file, settlement)) = bucket
            .settlements
            .into_iter()
            .find(|(_, s)| settlement_counts(&policy, &act_recs, s))
        else {
            return Ok(None);
        };
        Ok(Some(Settled {
            proposal,
            acts: bucket.acts,
            settlement,
            file,
        }))
    }

    /// Whether `store` already holds a copy of `id`.
    pub fn holds(&self, store: Store, id: &str) -> bool {
        self.buckets().get(id).is_some_and(|b| {
            b.copies
                .iter()
                .any(|c| c.store == store && c.proposal.id == id)
        })
    }

    /// Whether the tracked store already holds an act for `id` by the same
    /// `(session, author.witness)`.
    pub fn holds_tracked_act(&self, id: &str, session: Option<&str>, stamp: &Stamp) -> bool {
        self.buckets().get(id).is_some_and(|b| {
            b.acts.iter().any(|a| {
                a.store == Store::Tracked
                    && a.act.session.as_deref() == session
                    && a.act.author.witness == stamp.witness
            })
        })
    }

    /// Save a local proposal, create-new.
    pub fn save(&self, store: Store, p: &Proposal, probe: Probe) -> Result<(Saved, PathBuf)> {
        let _ = store;
        let file = super::path(&self.state, &p.id)?;
        Ok((super::save(&self.state, p, probe)?, file))
    }

    /// Save a tracked proposal: call-only `<id>.json` + `<id>.by-<8hex>.json`.
    pub fn save_tracked(
        &self,
        p: &Proposal,
        act: &ActRecord,
        probe: Probe,
    ) -> Result<SavedTracked> {
        let call_file = self.tracked_call_file(&p.id);
        let call_saved = save_json_at(&self.tracked, &call_file, &p.id, &p.to_call_json(), probe)?;
        let act_file = self.tracked_act_file(act);
        let act_stem = format!("{}-by-{}", act.id, act.digest8());
        let act_saved = save_json_at(&self.tracked, &act_file, &act_stem, &act.to_json(), probe)?;
        let mut created_rel = Vec::new();
        if matches!(call_saved, Saved::New) {
            created_rel.push(format!("{TRACKED_DIR}/{}.json", p.id));
        }
        if matches!(act_saved, Saved::New) {
            created_rel.push(format!(
                "{TRACKED_DIR}/{}.by-{}.json",
                act.id,
                act.digest8()
            ));
        }
        let saved = if created_rel.is_empty() {
            Saved::Existing
        } else {
            Saved::New
        };
        Ok(SavedTracked {
            saved,
            call_file,
            act_file,
            created_rel,
        })
    }

    /// Settle a pending proposal: writes `.settled-<8hex>.json` for tracked
    /// proposals (removing nothing from `.writfold/proposals/`); removes local copies.
    pub fn settle(
        &self,
        pending: &Pending,
        settlement: &Settlement,
        probe: Probe,
    ) -> Result<Option<String>> {
        let settled_rel = if pending.store() == Store::Tracked {
            let file = self.tracked_settled_file(settlement);
            let stem = format!("{}-settled-{}", settlement.id, settlement.digest8());
            save_json_at(&self.tracked, &file, &stem, &settlement.to_json(), probe)?;
            Some(format!(
                "{TRACKED_DIR}/{}.settled-{}.json",
                settlement.id,
                settlement.digest8()
            ))
        } else {
            None
        };
        for copy in &pending.copies {
            if copy.store == Store::Local {
                remove_if_present(&copy.file)?;
            }
        }
        Ok(settled_rel)
    }

    /// Remove every copy (used by local-only alias proposals).
    pub fn remove(&self, pending: &Pending) -> Result<()> {
        for copy in &pending.copies {
            remove_if_present(&copy.file)?;
        }
        Ok(())
    }
}

fn remove_if_present(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn ingest_tracked(map: &mut BTreeMap<String, Bucket>, file: PathBuf, stem: &str) {
    if let Some((id, suf)) = stem.split_once(".by-") {
        if valid_id(id)
            && valid_suffix(suf)
            && let Some(act) = read_json(&file).and_then(|v| ActRecord::from_json(&v))
            && act.id == id
        {
            map.entry(id.to_owned()).or_default().acts.push(ActFile {
                store: Store::Tracked,
                file,
                act,
            });
        }
    } else if let Some((id, suf)) = stem.split_once(".settled-") {
        if valid_id(id)
            && valid_suffix(suf)
            && let Some(s) = read_json(&file).and_then(|v| Settlement::from_json(&v))
            && s.id == id
        {
            map.entry(id.to_owned())
                .or_default()
                .settlements
                .push((file, s));
        }
    } else if valid_id(stem) {
        if let Ok(Some(proposal)) = read(&file, stem) {
            map.entry(stem.to_owned()).or_default().copies.push(Copy {
                store: Store::Tracked,
                file,
                proposal,
            });
        }
    } else if let Some((id, rest)) = stem.split_once('-')
        && valid_id(id)
        && !rest.is_empty()
        && let Ok(Some(proposal)) = read(&file, id)
    {
        let entry = map.entry(id.to_owned()).or_default();
        entry
            .acts
            .push(act_from_copy(Store::Tracked, &file, &proposal));
        entry.copies.push(Copy {
            store: Store::Tracked,
            file,
            proposal,
        });
    }
}

fn act_from_copy(store: Store, file: &Path, p: &Proposal) -> ActFile {
    ActFile {
        store,
        file: file.to_path_buf(),
        act: ActRecord {
            id: p.id.clone(),
            author: Stamp::unwitnessed(),
            session: p.session.clone(),
            run: p.run.clone(),
            created: p.created.clone(),
        },
    }
}

fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_str(&crate::files::text(file).ok()?).ok()
}

fn sort_bucket(b: &mut Bucket) {
    b.acts.sort_by(|a, c| {
        a.act
            .created
            .cmp(&c.act.created)
            .then_with(|| a.file.cmp(&c.file))
    });
    b.copies.sort_by(|a, c| {
        (a.store == Store::Local, &a.proposal.created, &a.file).cmp(&(
            c.store == Store::Local,
            &c.proposal.created,
            &c.file,
        ))
    });
    b.settlements
        .sort_by(|a, c| a.1.created.cmp(&c.1.created).then_with(|| a.0.cmp(&c.0)));
}

fn merged_proposal(b: &Bucket) -> Proposal {
    let mut base = b.copies[0].proposal.clone();
    if let Some(first) = b.acts.first() {
        base.created = first.act.created.clone();
        base.session = first.act.session.clone();
        base.run = first.act.run.clone();
    }
    base
}
