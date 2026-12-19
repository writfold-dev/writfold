//! A gate's change base (#507, `docs/rfcs/2026-12-18-gate-change-base.md`):
//! `base = "<revision>"` on a mechanical or observed repository gate, handed
//! to the command as `{base}` (one commit: the merge base of the revision
//! and the judged commit, resolved from local objects only) and recorded in
//! the receipt as the name given and the commit. A receipt decides only
//! while the base still resolves to that commit
//! ([`writfold_core::gate::base`], proved); every reader resolves it again
//! here, once, through [`Present`] and [`judge`].
//!
//! The pin claims that the base was this commit before the command, after
//! it and now. It does not say the command used it. Resolving through Git,
//! the key reader and the receipt's entry are tested here.
use super::def::Definition;
use super::subject::Subject;
use crate::defs::{Check, Field};
use crate::error::{KbError, Result};
use crate::workspace::{CANCELLED, budgets};
use std::collections::BTreeMap;
use writfold_core::gate::base::Base;
use writfold_core::pin::Pin;
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, MergeBase, gate_merge_base};

/// The classes whose receipts may record a base.
const CLASSES: [&str; 2] = ["mechanical", "observed"];

/// Whether `text` can name a revision here: one word, no control
/// characters, not an option.
pub fn is_revision(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && !text.starts_with('-')
        && !text.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// `base`: one revision name, on a mechanical or observed gate of a
/// repository.
pub fn check(c: &mut Check<'_>, class: &str) -> Option<Option<String>> {
    let candidate = matches!(c.doc.get("subject").map(|e| &e.value),
        Some(crate::defs::Slot::Value(v)) if matches!(&v.value, crate::defs::Value::Str(t) if t.text == "candidate"));
    if candidate || !CLASSES.contains(&class) {
        let why = "`base` is for mechanical and observed gates on a repository: no other gate runs a command about a change".to_owned();
        return (!c.not_here("base", why, "only a repository command gate takes it"))
            .then_some(None);
    }
    match c.text("base") {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(t) if is_revision(t.str()) => Some(Some(t.value.text)),
        Field::Got(t) => {
            let why = format!(
                "base {:?} is not a revision name (one word, no spaces, not starting with `-`)",
                t.str()
            );
            c.error("value.form", Some(t.span), why)
                .label("not a revision");
            None
        }
    }
}

/// The definition digest's line: only when declared, so a definition
/// without a base keeps the digest it always had.
pub fn canonical(base: Option<&str>) -> String {
    base.map_or_else(String::new, |name| format!("base={name}\n"))
}

/// What a receipt records of its base: the name given and the commit it
/// resolved to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pinned {
    pub given: String,
    pub commit: String,
}

/// What a name resolves to against the judged commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Resolved {
    One(String),
    Not(String),
}

impl Resolved {
    /// The reason in the words `gate run` refuses with.
    pub fn reason(&self) -> &str {
        match self {
            Resolved::One(_) => "resolves",
            Resolved::Not(why) => why,
        }
    }
}

/// Where a base is resolved: the subject and the commit judged.
pub struct At<'a> {
    pub subject: &'a Subject,
    pub commit: &'a GitObjectId,
    /// The names to resolve: every one a receipt in hand recorded.
    pub names: Vec<&'a str>,
}

/// The names every receipt in hand recorded as its base, to resolve once.
pub fn names<'a>(receipts: impl IntoIterator<Item = &'a super::receipt::Receipt>) -> Vec<&'a str> {
    receipts
        .into_iter()
        .filter_map(|r| r.base.as_ref().map(|b| b.given.as_str()))
        .collect()
}

/// Resolve `name` against `commit` (merge base, local objects only).
pub fn resolve(
    git: &GitExecutable<'_>,
    subject: &Subject,
    name: &str,
    commit: &GitObjectId,
) -> Resolved {
    let asked = budgets().and_then(|b| {
        gate_merge_base(git, &subject.git_dir, name, commit, b, &CANCELLED).map_err(KbError::from)
    });
    match asked {
        Ok(MergeBase::One(id)) => Resolved::One(id.as_str().to_owned()),
        Ok(MergeBase::Unknown) => Resolved::Not("unknown revision".into()),
        Ok(MergeBase::Several(n)) => Resolved::Not(format!("{n} merge bases")),
        Ok(MergeBase::None) => Resolved::Not("no common history".into()),
        Ok(MergeBase::Shallow) => Resolved::Not("history cut by a shallow clone".into()),
        Err(why) => Resolved::Not(format!("Git could not say: {why}")),
    }
}

/// What every declared or recorded base name resolves to now, by name. A
/// name not resolved here reads unresolved, so a reader that did not
/// resolve a receipt's base judges the receipt stale, never satisfied.
#[derive(Clone, Debug, Default)]
pub struct Present(BTreeMap<String, Resolved>);

impl Present {
    pub fn read(git: Option<&GitExecutable<'_>>, at: &At<'_>) -> Present {
        let mut out = BTreeMap::new();
        for name in &at.names {
            out.entry((*name).to_owned()).or_insert_with(|| match git {
                Some(git) => resolve(git, at.subject, name, at.commit),
                None => Resolved::Not("gates need Git".into()),
            });
        }
        Present(out)
    }

    fn now(&self, name: &str) -> Resolved {
        self.0
            .get(name)
            .cloned()
            .unwrap_or_else(|| Resolved::Not("not resolved by this reader".into()))
    }
}

/// One receipt's base judged against the present.
#[derive(Clone, Debug)]
pub struct Judged {
    /// What the kernel decides on.
    pub kernel: Base,
    pub recorded: Option<Pinned>,
    pub now: Option<Resolved>,
}

impl Default for Judged {
    fn default() -> Self {
        Judged {
            kernel: Base {
                declared: false,
                recorded: false,
                pin: Pin::Unreadable,
            },
            recorded: None,
            now: None,
        }
    }
}

/// Judge what a receipt recorded against what the definition declares and
/// the present ([`writfold_core::gate::base::pin`]). Whether a pin is
/// required is the definition's: a receipt that recorded none under a
/// definition that declares one is never current, whatever is passed.
pub fn judge(definition: &Definition, recorded: Option<&Pinned>, present: &Present) -> Judged {
    let now = recorded.map(|p| present.now(&p.given));
    let (resolved, commit) = match &now {
        Some(Resolved::One(id)) => (true, id.as_bytes()),
        Some(Resolved::Not(_)) | None => (false, &[][..]),
    };
    let was = recorded.map_or(&[][..], |p| p.commit.as_bytes());
    Judged {
        kernel: Base {
            declared: definition.base.is_some(),
            recorded: recorded.is_some(),
            pin: writfold_core::gate::base::pin(was, resolved, commit),
        },
        recorded: recorded.cloned(),
        now,
    }
}

impl Judged {
    /// Whether the base is as the receipt recorded it, or none is declared
    /// and none recorded.
    pub fn holds(&self) -> bool {
        let k = &self.kernel;
        k.declared == k.recorded && (!k.declared || k.pin == Pin::Held)
    }

    /// `base origin/main [moved: was 91c2d0a41f3e, now 5d0e77c2a9b1]`, or
    /// why it is unresolved; `None` when it holds.
    pub fn unheld(&self) -> Option<String> {
        if self.holds() {
            return None;
        }
        let short = |s: &str| s.get(..12).unwrap_or(s).to_owned();
        Some(match (&self.recorded, &self.now) {
            (None, _) if self.kernel.declared => {
                "base [not recorded: the receipt predates the definition's base]".into()
            }
            (None, _) => "base [recorded, but the definition declares none]".into(),
            (Some(p), Some(Resolved::One(now))) => format!(
                "base {} [moved: was {}, now {}]",
                p.given,
                short(&p.commit),
                short(now)
            ),
            (Some(p), Some(Resolved::Not(why))) => {
                format!("base {} [unresolved: {why}]", p.given)
            }
            (Some(p), None) => format!("base {} [unresolved]", p.given),
        })
    }
}

/// The `base=<name>@<commit>` word of a gate row: the name given and the
/// commit it was resolved to when the receipt was made.
pub fn word(recorded: Option<&Pinned>) -> String {
    recorded.map_or_else(String::new, |p| {
        format!(
            " base={}@{}",
            p.given,
            p.commit.get(..12).unwrap_or(&p.commit)
        )
    })
}

/// The base a run is about to use, resolved before the command: what the
/// receipt will record.
pub type Captured = Pinned;

/// The base `gate run` hands over and records, or the refusal naming why it
/// does not resolve: nothing is run or written. A gate without `base` has
/// none; `--base` on such a gate is refused.
pub fn capture(
    git: &GitExecutable<'_>,
    subject: &Subject,
    definition: &Definition,
    (asked, commit): (Option<&str>, &GitObjectId),
) -> Result<Option<Captured>> {
    let Some(declared) = definition.base.as_deref() else {
        return match asked {
            Some(_) => Err(KbError::Refused(format!(
                "gate {} declares no base, so --base does not apply; add `base = \"<revision>\"` and {{base}} to its argv",
                definition.id
            ))),
            None => Ok(None),
        };
    };
    let given = asked.unwrap_or(declared);
    if !is_revision(given) {
        return Err(KbError::Refused(format!(
            "--base {given:?} is not a revision name (one word, not starting with `-`)"
        )));
    }
    match resolve(git, subject, given, commit) {
        Resolved::One(id) => Ok(Some(Captured {
            given: given.to_owned(),
            commit: id,
        })),
        Resolved::Not(why) => Err(KbError::Refused(format!(
            "not run: gate {} needs a base, and {given} does not resolve to one commit here ({why}); nothing run or written",
            definition.id
        ))),
    }
}

/// What the base resolves to after the command, as the bytes the kernel
/// compares with the commit handed over (empty when it no longer resolves):
/// another answer makes the outcome unknown
/// ([`writfold_core::gate::base::outcome`]).
pub fn after(
    git: &GitExecutable<'_>,
    subject: &Subject,
    before: &Captured,
    commit: &GitObjectId,
) -> String {
    match resolve(git, subject, &before.given, commit) {
        Resolved::One(id) => id,
        Resolved::Not(_) => String::new(),
    }
}

/// The base's answer before the command (the one handed over) and after it,
/// for the judged `commit`. A gate without a base compares the commit with
/// itself, which changes nothing.
pub fn window(
    git: &GitExecutable<'_>,
    subject: &Subject,
    base: Option<&Captured>,
    commit: &GitObjectId,
) -> (String, String) {
    match base {
        Some(b) => (b.commit.clone(), after(git, subject, b, commit)),
        None => (commit.as_str().to_owned(), commit.as_str().to_owned()),
    }
}

#[cfg(test)]
mod tests;
