//! A gate that declares what a run is about (#1215): its receipts, waivers
//! and withdrawals grouped by subject, each subject judged as a gate is
//! judged, and the gate's answer over them.
//!
//! Which filing is about which subject, whether a withdrawal covers one and
//! what the gate answers are the kernel's
//! ([`writfold_core::gate::subject`]).
use super::about::{self, Binding, Values};
use super::def::Definition;
use super::judged::{On, Pins, Receipts, judge_one};
use super::receipt::{self, Receipt};
use super::statement::{self, Kind, Statement};
use super::status::{Filings, Judged};
use writfold_core::gate::{Standing, State, subject};

/// One subject of a gate as it stands.
pub struct Group<'a> {
    /// What is shown: the deciding receipt's values, else the text a
    /// statement or the reader names.
    pub values: Values,
    pub judged: Judged<'a>,
    /// The withdrawal that covers it.
    pub withdrawn: Option<(&'a statement::Filed, &'a Statement)>,
    /// A withdrawal of it that a later receipt spent.
    pub spent: Option<(&'a statement::Filed, &'a Statement)>,
    /// The receipt before the deciding one, when it recorded other bytes.
    pub earlier: Option<(&'a receipt::Filed, &'a Receipt)>,
}

/// Every subject of one gate and what the gate answers over them.
pub struct Subjects<'a> {
    /// Oldest first: subjects with no receipt, then by their newest one.
    pub groups: Vec<Group<'a>>,
    pub answer: subject::Answer,
    /// The place of the subject the reader named, when it named one; past
    /// the end when the run holds nothing about it.
    pub named: Option<usize>,
    /// The values the reader named.
    pub asked: Option<Values>,
}

type Said<'a> = (&'a statement::Filed, &'a Statement);

/// This gate's statements about the repository, oldest first.
fn said<'a>(filings: &'a Filings, gate: &str, repo: &str) -> Vec<Said<'a>> {
    let mut mine: Vec<Said<'a>> = (filings.statements.iter())
        .filter_map(|f| f.parsed.as_ref().ok().map(|s| (f, s)))
        .filter(|(_, s)| s.obligation == gate && s.subject == repo)
        .collect();
    mine.sort_by(|a, b| writfold_core::order::cmp((a.1.seq, &a.0.name), (b.1.seq, &b.0.name)));
    mine
}

/// The subjects the run holds anything about, oldest first.
fn keys(d: &Definition, mine: &Receipts<'_>, said: &[Said<'_>], on: On<'_>) -> Vec<Vec<u8>> {
    let mut keys: Vec<Vec<u8>> = Vec::new();
    for (_, s) in said.iter().filter(|(_, s)| s.kind == Kind::Waived) {
        let key = about::subject_digest(d, s.about.as_ref());
        if !key.is_empty() && !keys.contains(&key) {
            keys.push(key);
        }
    }
    for (_, r) in mine.iter().filter(|(_, r)| on_it(r, on)) {
        let key = about::subject_digest(d, r.about.as_ref());
        if !key.is_empty() {
            keys.retain(|k| *k != key);
            keys.push(key);
        }
    }
    keys
}

fn on_it(r: &Receipt, (repo, record): On<'_>) -> bool {
    r.repo == repo && super::record::bound(record, r.record.as_ref())
}

/// The newest withdrawal that covers the subject `key`, and else the newest
/// one that no longer does.
fn withdrawals<'a>(
    d: &Definition,
    said: &[Said<'a>],
    key: &[u8],
    receipts: &[Vec<u8>],
) -> (Option<Said<'a>>, Option<Said<'a>>) {
    let about: Vec<Said<'a>> = (said.iter())
        .filter(|(_, s)| {
            s.kind == Kind::Withdrawn
                && subject::same(&about::subject_digest(d, s.about.as_ref()), key)
        })
        .copied()
        .collect();
    let holds = |(_, s): &Said<'a>| {
        let seen: Vec<Vec<u8>> = s.seen.iter().map(|d| d.as_bytes().to_vec()).collect();
        let recorded = about::subject_digest(d, s.about.as_ref());
        subject::withdrawn(true, true, &recorded, key, true, &seen, receipts)
    };
    match about.iter().rev().find(|s| holds(s)) {
        Some(found) => (Some(*found), None),
        None => (None, about.last().copied()),
    }
}

/// The receipt before the deciding one of this subject, when it recorded
/// other bytes for a file.
fn earlier<'a>(
    of: &[(&'a receipt::Filed, &'a Receipt)],
    decides: Option<(&receipt::Filed, &Receipt)>,
) -> Option<(&'a receipt::Filed, &'a Receipt)> {
    let (f, r) = decides?;
    let at = of.iter().position(|(o, _)| o.path == f.path)?;
    let before = of.get(at.checked_sub(1)?).copied()?;
    let digests = |r: &Receipt| {
        let files = r.about.as_ref().map(about::files).unwrap_or_default();
        files.into_iter().map(|f| f.digest).collect::<Vec<_>>()
    };
    (digests(before.1) != digests(r)).then_some(before)
}

/// What every judgment of one gate shares.
struct Gate<'a, 's> {
    d: &'s Definition,
    mine: &'s Receipts<'a>,
    filings: &'a Filings,
    on: On<'s>,
    content: &'s str,
    pins: Pins<'s>,
}

impl<'a> Gate<'a, '_> {
    fn judge(&self, key: Vec<u8>, offered: &[(String, String)]) -> Judged<'a> {
        let binding = Binding::of(self.d, key);
        judge_one(
            self.d.clone(),
            self.mine,
            self.filings,
            self.on,
            self.content,
            self.pins,
            (&binding, offered),
        )
    }

    fn group(&self, said: &[Said<'a>], key: &[u8], offered: &[(String, String)]) -> Group<'a> {
        let of: Vec<(&'a receipt::Filed, &'a Receipt)> = (self.mine.iter())
            .filter(|(_, r)| {
                on_it(r, self.on) && about::subject_digest(self.d, r.about.as_ref()) == key
            })
            .copied()
            .collect();
        let digests: Vec<Vec<u8>> = of
            .iter()
            .map(|(_, r)| r.digest.as_bytes().to_vec())
            .collect();
        let judged = self.judge(key.to_vec(), offered);
        let (withdrawn, spent) = withdrawals(self.d, said, key, &digests);
        let stated = || {
            (said.iter().rev())
                .filter(|(_, s)| about::subject_digest(self.d, s.about.as_ref()) == key)
                .find_map(|(_, s)| s.about.clone())
        };
        let values = (judged.receipt)
            .and_then(|(_, r)| r.about.clone())
            .or_else(|| of.last().and_then(|(_, r)| r.about.clone()))
            .or_else(stated)
            .unwrap_or_default();
        Group {
            values,
            earlier: earlier(&of, judged.receipt),
            judged,
            withdrawn,
            spent,
        }
    }
}

/// The place whose judgment stands for the gate when it is met: the named
/// one, else the newest that is asked about, one met by a statement before
/// one a check met, so a statement is not hidden.
fn met_by(groups: &[Group<'_>], named: Option<usize>) -> Option<usize> {
    let asked = |g: &Group<'_>| g.withdrawn.is_none();
    named.or_else(|| {
        (groups.iter())
            .rposition(|g| asked(g) && g.judged.standing != Standing::Checked(State::Satisfied))
            .or_else(|| groups.iter().rposition(asked))
    })
}

/// Judge a gate that declares `about` or `about_files` from the receipts of
/// it, `mine`.
pub(super) fn judge<'a>(
    d: Definition,
    mine: &Receipts<'a>,
    filings: &'a Filings,
    on: On<'_>,
    content: &str,
    pins: Pins<'_>,
) -> Judged<'a> {
    let asked = filings.asked.get(&d.id);
    let wanted = asked.map(|n| about::subject_digest(&d, Some(&n.values)));
    let said = said(filings, &d.id, on.0);
    let keys = keys(&d, mine, &said, on);
    let gate = Gate {
        d: &d,
        mine,
        filings,
        on,
        content,
        pins,
    };
    let named = wanted
        .as_ref()
        .map(|w| keys.iter().position(|k| k == w).unwrap_or(keys.len()));
    let groups: Vec<Group<'a>> = (keys.iter().enumerate())
        .map(|(i, key)| {
            let offered = match (named == Some(i), asked) {
                (true, Some(n)) => n.offered.as_slice(),
                _ => &[],
            };
            gate.group(&said, key, offered)
        })
        .collect();
    let subjects: Vec<subject::Subject> = (groups.iter())
        .map(|g| subject::Subject {
            met: g.judged.met(),
            withdrawn: g.withdrawn.is_some(),
        })
        .collect();
    let answer = subject::answer(named, &subjects);
    let decides = match answer {
        subject::Answer::Unmet(i) => Some(i),
        subject::Answer::Met => met_by(&groups, named),
        subject::Answer::NoneYet | subject::Answer::AllWithdrawn => None,
    };
    let key = decides
        .and_then(|i| keys.get(i).cloned())
        .unwrap_or_default();
    let offered = match (named.is_some() && named == decides, asked) {
        (true, Some(n)) => n.offered.as_slice(),
        _ => &[],
    };
    let mut judged = gate.judge(key, offered);
    judged.subjects = Some(Box::new(Subjects {
        groups,
        answer,
        named,
        asked: asked.map(|n| n.values.clone()),
    }));
    judged
}

impl Judged<'_> {
    /// The text values of the subject that answers for the gate: the unmet
    /// one, or the one the reader named.
    pub fn owed_values(&self) -> Option<&Values> {
        let subjects = self.subjects.as_ref()?;
        match subjects.answer {
            subject::Answer::Unmet(i) => subjects.groups.get(i).map(|g| &g.values),
            _ => subjects.asked.as_ref(),
        }
    }

    /// The gate by name, with the subject that answers for it: `review
    /// about pr=org/repo#12`.
    pub fn label(&self) -> String {
        let id = &self.definition.id;
        let text = self
            .owed_values()
            .map(|v| about::label(&self.definition, v));
        match text.filter(|t| !t.is_empty()) {
            Some(text) => format!("{id} about {text}"),
            None => id.clone(),
        }
    }
}
