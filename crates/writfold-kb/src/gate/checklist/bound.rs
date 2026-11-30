//! Binding notes under a checklist item (gate-evidence spec, stage 2):
//! report only, never a standing. For an item that stands `supported` or
//! `none-found`, each cited reference is noted when
//! - it is a look recorded `--for` another item (`other-item`): under
//!   `evidence = "own"` it would not answer this item
//!   ([`writfold_core::bind::answers`]);
//! - the same reference backs other items that stand on it (`shared`), with
//!   how many. A count is shown, never decided on.
//!
//! Classifying a reference ([`Bound`]) is plumbing over the run's
//! observation files; the decision is the kernel's.
use super::cover::{Cited, Cover};
use super::judge::Entry;
use super::spec::Item as Spec;
use super::takes::{ALL, phrase, word};
use crate::emit::More;
use crate::error::{KbError, Result};
use crate::gate::def::Definition;
use crate::gate::status::Judged;
use crate::observe::Filed;
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::bind::{self, Bound, For, Issuer, Need, Ref, Takes};
use writfold_core::checklist::Item;
use writfold_core::checklist::Outcome;

/// Where a run's references were recorded for: its looks (`observe
/// --for`), and the KB root its reports' invocation records are read from.
pub struct Looks<'a> {
    pub observed: &'a [Filed],
    pub root: &'a std::path::Path,
}

/// The gate a reference names: `gate:<id>`, or a receipt
/// `runs/<run>/gates/<id>-<stamp>-<hex>.json`.
fn gate_of(c: &Cited) -> Option<&str> {
    if let Some(id) = c.reference.trim().strip_prefix("gate:") {
        return Some(id.trim());
    }
    let (_, name) = c
        .path
        .as_deref()?
        .strip_prefix("runs/")?
        .split_once("/gates/")?;
    let mut parts = name.strip_suffix(".json")?.rsplitn(3, '-');
    let (_hex, _stamp) = (parts.next()?, parts.next()?);
    parts.next()
}

/// How a cited reference relates to `gate`.`item`, with the item a look
/// recorded for another item names: `Named` when it is a gate the item's
/// `evidence_from` names.
pub fn classify(looks: &Looks<'_>, c: &Cited, gate: &str, item: &Spec) -> (Bound, Option<String>) {
    let names = gate_of(c).is_some_and(|g| item.from.iter().any(|f| f == g))
        || profile(looks, c).is_some_and(|p| item.agents.contains(&p));
    let item = item.id.as_str();
    // A worker's report (`delivery:`) is bound by its invocation's `--for`.
    let made_for = match c.path.as_deref() {
        Some(p) if p.contains("/invocations/") => {
            crate::agents::invocation::read_for(looks.root, p)
        }
        Some(p) => (looks.observed.iter())
            .find(|f| f.path == p)
            .and_then(|f| f.parsed.as_ref().ok())
            .and_then(|o| o.item.clone()),
        None => None,
    };
    let (aim, other) = match made_for.as_ref() {
        None => (For::Nobody, None),
        Some((g, i)) if g == gate && i == item => (For::This, None),
        Some((g, i)) => (For::Other, Some(format!("{g}.{i}"))),
    };
    (bind::relate(names, aim), other)
}

/// The agent profile a worker's report was prepared for, read from its
/// invocation record; `None` for any other reference. A note or a look
/// that names a profile is not a report.
fn profile(looks: &Looks<'_>, c: &Cited) -> Option<String> {
    let p = c.path.as_deref().filter(|p| p.contains("/invocations/"))?;
    crate::agents::invocation::read_agent(looks.root, p)
}

/// The refusal for an item that names agent profiles when a cited report
/// is of another profile.
fn profile_refusal(
    looks: &Looks<'_>,
    d: &Definition,
    spec: &Spec,
    cited: &[Cited],
) -> Option<KbError> {
    if spec.agents.is_empty() {
        return None;
    }
    let (c, other) = cited.iter().find_map(|c| {
        profile(looks, c)
            .filter(|p| !spec.agents.contains(p))
            .map(|p| (c, p))
    })?;
    let at = crate::gate::policy::key_line(d, "evidence_from");
    Some(KbError::Refused(format!(
        "{}.{} takes {} (evidence_from @{}:{at}): {} is a report of {other}",
        d.id,
        spec.id,
        super::evidence::wanted(&d.id, spec),
        d.path,
        c.reference.trim()
    )))
}

/// Who issued a reference (law P), from its form: a worker's report, a
/// look, a statement file, a gate's receipt or standing (a statement when
/// it grounds as attested), else a citation compared by bytes.
pub fn issuer(c: &Cited) -> Issuer {
    let path = c.path.as_deref().unwrap_or("");
    if path.contains("/invocations/") || c.reference.trim().starts_with("delivery:") {
        Issuer::Report
    } else if path.contains("/observed/") {
        Issuer::Look
    } else if path.contains("/statements/") {
        Issuer::Statement
    } else if gate_of(c).is_some() {
        match c.grounding {
            writfold_core::grounding::Grounding::Attested => Issuer::Statement,
            _ => Issuer::Check,
        }
    } else {
        Issuer::Citation
    }
}

/// What identifies a reference across rows: its file, else its text.
fn key(c: &Cited) -> &str {
    c.path.as_deref().unwrap_or(&c.reference)
}

/// The row an item stands on, when it stands on evidence.
fn standing_on<'a>(e: &Entry<'a>) -> Option<&'a Cover> {
    match (e.item, e.row) {
        (Item::Supported | Item::NoneFound, Some((_, c))) => Some(c),
        _ => None,
    }
}

/// One note about `c`: a file reference is pointed at (`@path:1`), any
/// other reference is named in the text.
fn note(c: &Cited, flag: &str, said: &str) -> More {
    let text = match &c.path {
        Some(_) => said.to_owned(),
        None => format!("{} {said}", super::judge::short(&c.reference)),
    };
    More {
        label: "bound",
        text,
        line: c.path.as_ref().map(|_| 1),
        path: c.path.clone(),
        flags: vec![flag.to_owned()],
        ..More::default()
    }
}

/// The notes under one entry; `backs` counts the items each reference
/// backs across every checklist judged.
fn notes(looks: &Looks<'_>, backs: &BTreeMap<String, usize>, gate: &str, e: &Entry) -> Vec<More> {
    let Some(row) = standing_on(e) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for c in row.evidence.iter().filter(|c| seen.insert(key(c))) {
        let (bound, other) = classify(looks, c, gate, &e.spec);
        if let Some(other) = other.filter(|_| !bind::answers(Need::Own, bound)) {
            let said = format!("recorded for {other}, not this item");
            out.push(note(c, "other-item", &said));
        }
        let others = backs.get(key(c)).copied().unwrap_or(0).saturating_sub(1);
        if others > 0 {
            let s = if others == 1 { "" } else { "s" };
            let said = format!("also backs {others} other item{s}");
            out.push(note(c, "shared", &said));
        }
    }
    out
}

/// Fill [`Entry::bound`] for every checklist item judged.
pub fn annotate(looks: &Looks<'_>, judged: &mut [Judged<'_>]) {
    let mut backs: BTreeMap<String, usize> = BTreeMap::new();
    for view in judged.iter().filter_map(|j| j.checklist.as_ref()) {
        for row in view.entries.iter().filter_map(standing_on) {
            let mut seen = BTreeSet::new();
            for c in row.evidence.iter().filter(|c| seen.insert(key(c))) {
                *backs.entry(key(c).to_owned()).or_default() += 1;
            }
        }
    }
    for j in judged.iter_mut() {
        let gate = j.definition.id.clone();
        let Some(view) = j.checklist.as_mut() else {
            continue;
        };
        for entry in &mut view.entries {
            let found = notes(looks, &backs, &gate, entry);
            entry.bound = found;
        }
    }
}

/// Whether the cited references answer `item` under `allowed`
/// ([`bind::answered_under`]); `grounded` says whether they are all
/// grounded now.
pub fn answered(
    looks: &Looks<'_>,
    (gate, item): (&str, &Spec),
    cited: &[Cited],
    grounded: bool,
    allowed: &Takes,
) -> bool {
    let refs: Vec<Ref> = (cited.iter())
        .map(|c| Ref {
            grounded,
            bound: classify(looks, c, gate, item).0,
            issuer: issuer(c),
        })
        .collect();
    bind::answered_under(item.need, allowed, &refs)
}

/// The issuers a row of `outcome` is judged under: the checklist's
/// `takes` for `supported`; every issuer for `none-found`, whose looks
/// `takes` does not narrow.
pub fn allowed(d: &Definition, outcome: Outcome) -> Takes {
    match (outcome, d.checklist.as_ref()) {
        (Outcome::Supported, Some(s)) => s.provenance.allowed(),
        _ => ALL,
    }
}

/// The issuers cited that `takes` leaves out, and where `takes` is.
pub fn untaken(d: &Definition, cited: &[Cited]) -> Option<(Vec<Issuer>, String)> {
    let list = d.checklist.as_ref()?.provenance.takes.as_ref()?;
    let mut out: Vec<Issuer> = Vec::new();
    for i in cited.iter().map(issuer) {
        if !list.contains(&i) && !out.contains(&i) {
            out.push(i);
        }
    }
    let at = crate::gate::policy::key_line(d, "takes");
    Some((out, format!("takes @{}:{at}", d.path)))
}

/// The refusal for references that would answer with every issuer taken
/// but are of issuers `takes` leaves out.
fn issuer_refusal(d: &Definition, item: &str, cited: &[Cited]) -> Option<KbError> {
    let list = d.checklist.as_ref()?.provenance.takes.as_ref()?;
    let (_, at) = untaken(d, cited)?;
    let first = cited.iter().find(|c| !list.contains(&issuer(c)))?;
    let shown = first
        .path
        .clone()
        .unwrap_or_else(|| first.reference.clone());
    Some(KbError::Refused(format!(
        "{}.{item} takes evidence issued by {} ({at}): {shown} is a {}",
        d.id,
        phrase(list),
        word(issuer(first))
    )))
}

/// Refuse a new `supported` or `none-found` row whose references do not
/// answer its item.
pub fn require(
    looks: &Looks<'_>,
    d: &Definition,
    (item, outcome): (&str, Outcome),
    cited: &[Cited],
) -> Result<()> {
    let Some(spec) = d.checklist.as_ref().and_then(|s| s.item(item)) else {
        return Ok(());
    };
    if answered(looks, (&d.id, spec), cited, true, &allowed(d, outcome)) {
        return Ok(());
    }
    if answered(looks, (&d.id, spec), cited, true, &ALL)
        && let Some(refused) = issuer_refusal(d, item, cited)
    {
        return Err(refused);
    }
    if let Some(refused) = profile_refusal(looks, d, spec, cited) {
        return Err(refused);
    }
    let key = match spec.need {
        Need::Named => "evidence_from",
        Need::Own if !spec_listed(d, item) => "evidence",
        Need::Any | Need::Own => "own_evidence",
    };
    let at = crate::gate::policy::key_line(d, key);
    Err(KbError::Refused(format!(
        "{}.{item} takes {} ({key} @{}:{at}): none of the cited references does",
        d.id,
        super::evidence::wanted(&d.id, spec),
        d.path
    )))
}

/// Whether `item` is in the checklist's `own_evidence`.
fn spec_listed(d: &Definition, item: &str) -> bool {
    (d.checklist.as_ref())
        .and_then(|s| s.own_evidence.as_ref())
        .is_some_and(|l| l.iter().any(|i| i == item))
}

#[cfg(test)]
mod tests {
    use super::{Cited, gate_of};
    use writfold_core::grounding::Grounding;

    fn cited(reference: &str, path: Option<&str>) -> Cited {
        Cited {
            reference: reference.into(),
            grounding: Grounding::Grounded,
            standing: "satisfied".into(),
            path: path.map(str::to_owned),
        }
    }

    #[test]
    fn a_gate_is_named_by_its_reference_or_its_receipt() {
        assert_eq!(gate_of(&cited("gate:unit", None)), Some("unit"));
        let receipt = "runs/run-1/gates/docs-sweep-20261119T100504Z-ae033a.json";
        assert_eq!(gate_of(&cited("x", Some(receipt))), Some("docs-sweep"));
        let look = "runs/run-1/observed/20261119T100504Z-ae033a.json";
        assert_eq!(gate_of(&cited("x", Some(look))), None);
        assert_eq!(gate_of(&cited("⟦cite kind=web⟧", None)), None);
    }
}
