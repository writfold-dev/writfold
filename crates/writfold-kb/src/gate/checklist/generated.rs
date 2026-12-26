//! Generated checklist items (#156, RFC 2026-11-25-kb-research-contracts):
//!
//! ```toml
//! items_from = "related-scope/manifest.json"   # <scope gate>/<retained file>
//! units = "pairs"                               # or "each" (#375)
//! empty = "allowed"                             # else an empty universe is not covered
//! ```
//!
//! The items are not written in the definition: they are made from the
//! manifest the scope gate's current passing receipt kept, one per
//! unordered pair of members ([`writfold_core::units::pairs`]), named
//! `<id>~<id>` with the ids in byte order, or with `units = "each"` one
//! per member ([`writfold_core::listing::each`]), named by its id
//! ([`super::members`]). Whether there is a universe at
//! all is [`writfold_core::units::universe`] (#165): the scope gate passes
//! by a check, its kept file reads as a complete `writfold-manifest/1`,
//! every member is inside both scopes, no two members make one unit name,
//! within 64 members. Without one there are no items and the checklist is
//! not covered ([`writfold_core::units::generated`]). The members' digest
//! joins the definition digest in rows ([`rows_digest`]), so when the scope
//! runs again over other members every earlier row is stale. Each unit takes evidence of its own: a report
//! prepared `--for` it. Reading the manifest and naming units are tested
//! here; the decisions are the kernel's.
pub use super::members::Member;
use super::members::{manifest, members_digest, same_name, units};
use crate::defs::{Check, Field};
use crate::gate::def::Definition;
use crate::gate::status::GateReport;
use writfold_core::gate::{Standing, State};
use writfold_core::units::{Absent, Scope};

/// The keys only a generated checklist uses.
pub const KEYS: [&str; 3] = ["items_from", "units", "empty"];
const UNITS: [&str; 3] = ["pairs", "blocks", "each"];
const EMPTY: [&str; 2] = ["allowed", "refused"];

/// Where a generated checklist's items come from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct From {
    /// The scope gate.
    pub gate: String,
    /// The retained file of its receipt.
    pub file: String,
    /// `empty = "allowed"`: a universe with no unit is covered.
    pub allow_empty: bool,
    /// The digest of the manifest the items were made from, once expanded
    /// (not part of the definition: the run's pin keeps the definition).
    pub manifest: Option<String>,
    /// `items_from = "candidate"`, `units = "blocks"` (#221): an item per
    /// block of a candidate, named by its digest ([`super::blocks`]).
    pub blocks: bool,
    /// `units = "each"` (#375): an item per member.
    pub each: bool,
}

impl From {
    /// The line the definition digest adds.
    pub fn canonical(&self) -> String {
        if self.blocks {
            return super::blocks::CANONICAL.to_owned();
        }
        let rule = if self.each { "each" } else { "pairs" };
        format!(
            "items_from={}/{}\nunits={rule}\nempty={}\n",
            self.gate, self.file, self.allow_empty
        )
    }
}

pub(super) fn closed(c: &mut Check<'_>, key: &str, set: &[&str], default: &str) -> Option<String> {
    match c.text(key) {
        Field::Absent => Some(default.to_owned()),
        Field::Bad => None,
        Field::Got(v) if set.contains(&v.str()) => Some(v.value.text),
        Field::Got(v) => {
            let why = format!("`{key}` is {:?}, not one of {}", v.str(), set.join(", "));
            c.unknown_value(v.span, why, "not known", v.str(), set, '"');
            None
        }
    }
}

/// `items_from`, `units` and `empty`: `Some(None)` when `items_from` is
/// absent (and so are the others), `None` on a fault.
pub fn check(c: &mut Check<'_>) -> Option<Option<From>> {
    let from = match c.text("items_from") {
        Field::Absent => {
            let mut ok = true;
            for key in ["units", "empty"] {
                let why = format!("`{key}` is for a checklist with items_from");
                ok &= !c.not_here(key, why, "only a generated checklist takes it");
            }
            return ok.then_some(None);
        }
        Field::Bad => return None,
        Field::Got(v) => v,
    };
    if from.str() == super::blocks::FROM {
        return super::blocks::check(c, &from);
    }
    let parts = from.str().split_once('/');
    let well =
        parts.filter(|(g, f)| crate::write::is_slug(g) && crate::gate::retain::well_named(f));
    let units = closed(c, "units", &UNITS, "pairs");
    let empty = closed(c, "empty", &EMPTY, "refused");
    let Some((gate, file)) = well else {
        let why = format!(
            "items_from {:?} must be <scope gate>/<retained file>",
            from.str()
        );
        c.error("value.form", Some(from.span), why)
            .label("not gate/file");
        return None;
    };
    let units = units?;
    super::blocks::pairs_only(c, units.as_str())?;
    Some(Some(From {
        gate: gate.to_owned(),
        file: file.to_owned(),
        allow_empty: empty? == "allowed",
        manifest: None,
        blocks: false,
        each: units == "each",
    }))
}

/// A generated checklist's universe, as found for one run and subject.
#[derive(Clone, Debug, Default)]
pub struct Universe {
    /// [`writfold_core::units::universe`] holds: the scope gate passes
    /// now and its manifest is judged usable.
    pub present: bool,
    pub units: usize,
    /// Why there are no items, when there are none.
    pub why: Option<String>,
    /// The members, sorted by id, when the manifest read (#166).
    pub members: Vec<Member>,
    /// The digest of the seed's bytes, when the manifest records it (#166).
    pub seed: Option<String>,
    /// One unit per member (`units = "each"`, #375).
    pub each: bool,
}

/// The scope gate's judgment and the path of its kept file.
fn kept<'r>(
    plain: &'r GateReport<'_>,
    from: &From,
) -> Option<(&'r crate::gate::status::Judged<'r>, Option<String>)> {
    let j = plain.gates.iter().find(|j| j.definition.id == from.gate)?;
    let path = j.receipt.and_then(|(filed, _)| {
        let stem = filed.path.strip_suffix(".json").unwrap_or(&filed.path);
        let (run_dir, name) = stem.split_once("/gates/")?;
        Some(format!(
            "{run_dir}/{}/{name}/{}",
            crate::gate::retain::DIR,
            from.file
        ))
    });
    Some((j, path))
}

/// The first path, of the members and the seed, outside the scope gate's
/// or the checklist's scope: a change to it would move no standing.
fn outside<'m>(paths: impl Iterator<Item = &'m str>, scopes: [&[&str]; 2]) -> Option<&'m str> {
    let mut paths = paths;
    paths.find(|path| {
        !scopes
            .iter()
            .all(|p| writfold_core::scope::in_scope(p, path))
    })
}

/// Why there is no universe, in words.
fn why(a: Absent, from: &From, found: &Found<'_>) -> String {
    let (g, file) = (&from.gate, &from.file);
    match a {
        Absent::NoGate => format!("no scope gate {g} on this subject"),
        Absent::NotChecked => format!(
            "the scope gate {g} is {}, not satisfied by a check: writfold kb gate run {g}",
            found.standing.name()
        ),
        Absent::Unreadable => format!("the scope's {file} does not read: {}", found.error),
        Absent::NotManifest => format!(
            "the scope's {file} does not read as a manifest: {}",
            found.error
        ),
        Absent::Partial => format!(
            "the scope's {file} says coverage partial: the walk did not read every link; writfold kb gate run {g}"
        ),
        Absent::OutsideScope => format!(
            "{g}'s manifest lists {}, which is outside the scope of {g} or of this checklist; a change to it would not make the scope stale",
            found.outside
        ),
        Absent::SameName => format!(
            "two members of {g}'s manifest make one unit name ({}): an id holds ~, is listed twice, or names the same row file as another",
            found.same
        ),
        Absent::OverCap => format!(
            "the scope has {} members; {} units take at most {}",
            found.count,
            if from.each { "member" } else { "pair" },
            writfold_core::units::MAX_MEMBERS
        ),
    }
}

/// What was found, for [`why`].
struct Found<'a> {
    standing: Standing,
    error: String,
    outside: &'a str,
    same: String,
    count: usize,
}

/// The universe of a generated checklist `d` (scope `checklist_scope`):
/// the facts classified, the decision the kernel's.
fn universe(
    root: &std::path::Path,
    plain: &GateReport<'_>,
    from: &From,
    checklist_scope: &[&str],
) -> Universe {
    let (judged, path) = kept(plain, from).map_or((None, None), |(j, p)| (Some(j), p));
    let standing = judged.map_or(Standing::Checked(State::Open), |j| j.standing);
    let bytes = match path {
        None => Err("the scope gate has no receipt".to_owned()),
        Some(p) => crate::files::whole(root.join(&p)).map_err(|e| format!("{p} ({e})")),
    };
    let read = bytes
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|b| manifest(b));
    let members = read.as_ref().map_or(&[][..], |r| r.members.as_slice());
    let scope_gate = judged.map_or_else(Vec::new, |j| j.definition.patterns());
    let seed_path = read.as_ref().ok().and_then(|r| r.seed_path.as_deref());
    let paths = (members.iter().map(|m| m.path.as_str())).chain(seed_path);
    let out = outside(paths, [&scope_gate, checklist_scope]);
    let same = same_name(members);
    let facts = Scope {
        defined: judged.is_some(),
        standing,
        reads: bytes.is_ok(),
        manifest: read.is_ok(),
        complete: read.as_ref().is_ok_and(|r| r.complete),
        inside: out.is_none(),
        distinct: same.is_none(),
        members: members.len(),
    };
    let error = match (&bytes, &read) {
        (Err(e), _) | (_, Err(e)) => e.clone(),
        _ => String::new(),
    };
    let words = Found {
        standing,
        error,
        outside: out.unwrap_or_default(),
        same: same.unwrap_or_default(),
        count: members.len(),
    };
    match writfold_core::units::universe(&facts) {
        Err(a) => Universe {
            why: Some(why(a, from, &words)),
            ..Universe::default()
        },
        Ok(()) => Universe {
            present: true,
            units: 0,
            why: None,
            members: members.to_vec(),
            seed: read.ok().and_then(|r| r.seed),
            each: from.each,
        },
    }
}

/// The digest a cover row records and is judged against: the definition's,
/// joined with the manifest's for a generated checklist, so a row about
/// other members is stale while the definition (and its pin) is unchanged.
pub fn rows_digest(d: &Definition) -> String {
    match d
        .checklist
        .as_ref()
        .and_then(|s| s.generated.as_ref())
        .and_then(|g| g.manifest.as_ref())
    {
        Some(m) => crate::deliver::candidate::sha(format!("{}\nmanifest={m}", d.digest).as_bytes()),
        None => d.digest.clone(),
    }
}

/// `d` with its items made from the scope's manifest, and the manifest's
/// digest kept for [`rows_digest`]; a definition that is not a generated
/// checklist is returned as it is.
pub fn expand(
    root: &std::path::Path,
    plain: &GateReport<'_>,
    mut d: Definition,
) -> (Definition, Option<Universe>) {
    let Some(from) = d.checklist.as_ref().and_then(|s| s.generated.clone()) else {
        return (d, None);
    };
    if from.blocks {
        return (d, Some(super::blocks::universe()));
    }
    let mut u = universe(root, plain, &from, &d.patterns());
    if !u.present {
        return (d, Some(u));
    }
    let ids: Vec<&str> = u.members.iter().map(|m| m.id.as_str()).collect();
    let items = units(&ids, from.each);
    u.units = items.len();
    let manifest = members_digest(&u.members);
    if let Some(spec) = d.checklist.as_mut() {
        spec.items = items;
        if let Some(g) = spec.generated.as_mut() {
            g.manifest = Some(manifest);
        }
    }
    let fewer = if from.each {
        "no members"
    } else {
        "fewer than two members"
    };
    u.why = (u.units == 0 && !from.allow_empty)
        .then(|| format!("the scope has {fewer}, and empty is not allowed"));
    (d, Some(u))
}
