//! What a policy leaves open (#394, RFC `2026-12-04-defaults-in-view`):
//! each place a permissive default can be closed, its value as written
//! (or `absent`), and how it stands by the `[[default]]` table generated
//! from `laws/laws.toml` ([`super::policy_defaults`]): open, soaking or
//! closed. The count of open places is the proved
//! [`writfold_core::account::remainder`] of their account, and "none open"
//! is [`writfold_core::account::search`] over every policy file read
//! (`Calculus.none_open_iff`, `none_open_needs_read`). Reading each value
//! and the rows' words are tested, not proved.
use super::policy_defaults::{DEFAULTS, Permissive};
use crate::emit::Row;
use crate::gate::def::Definition;
use crate::guard::rules::{Event, Require};
use serde_json::json;
use std::path::Path;
use writfold_core::account::{Member, remainder, search};
use writfold_core::guard::{Fact, Mode};

/// One place a default can be closed: its key, what it is (a gate, a
/// mode, a file), where, and its value as written.
#[derive(Clone, Debug)]
pub struct Place {
    pub key: &'static str,
    pub name: String,
    pub path: String,
    pub value: String,
}

/// How a place stands under its `[[default]]` row (`Calculus.Stand`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stand {
    Closed,
    Soaking,
    Open,
}

fn place(key: &'static str, name: &str, path: &str, value: &str) -> Place {
    Place {
        key,
        name: name.to_owned(),
        path: path.to_owned(),
        value: value.to_owned(),
    }
}

/// How `p` stands; `None` for a key no row names.
pub fn stand(p: &Place) -> Option<(Stand, &'static Permissive)> {
    let row = DEFAULTS.iter().find(|d| d.key == p.key)?;
    let s = if row.open.contains(&p.value.as_str()) {
        Stand::Open
    } else if row.soak.contains(&p.value.as_str()) {
        Stand::Soaking
    } else {
        Stand::Closed
    };
    Some((s, row))
}

/// Every place of the KB root and the repository in view, and whether
/// every policy file was read (a file that does not parse is not).
pub fn places(root: &Path, cwd: &Path, defs: &[Definition], read: bool) -> (Vec<Place>, bool) {
    let mut out = Vec::new();
    let mut whole = read;
    whole &= super::policy_open_read::delivery(root, &mut out);
    whole &= super::policy_open_read::site(root, &mut out);
    whole &= super::policy_open_read::runs(root, &mut out);
    whole &= super::policy_open_read::required(root, cwd, &mut out);
    whole &= super::policy_open_read::modes(root, &mut out);
    for d in defs {
        gate(d, &mut out);
    }
    let (rules, problems) = crate::guard::rules::all(root, cwd);
    whole &= problems.is_empty();
    let published = (rules.iter())
        .filter(|r| r.event == Event::Stop && r.require.contains(&Require::Published))
        .map(|r| match (r.block, r.mode) {
            (Some(_), Mode::Enforce) => "block",
            _ => "nudge",
        })
        .min_by_key(|v| *v == "nudge");
    out.push(place(
        "kb.published",
        "stop rules",
        ".writfold/guards/",
        published.unwrap_or("absent"),
    ));
    for r in rules.iter().filter(|r| r.event == Event::PreToolUse) {
        out.push(place("mode", &r.id, &r.path, r.mode.name()));
    }
    for r in rules.iter().filter(|r| r.audit_until.is_some()) {
        if let Some(end) = &r.audit_until {
            out.push(place("audit_until", &r.id, &r.path, &end.text));
        }
    }
    (out, whole)
}

/// A gate's `accept`, and a checklist's `takes`, `evidence` and
/// `not_applicable`.
fn gate(d: &Definition, out: &mut Vec<Place>) {
    let accept = match &d.accept {
        None => "absent",
        Some(a) if a.iter().any(|w| w == "waived") => "waived",
        Some(_) => "narrowed",
    };
    out.push(place("accept", &d.id, &d.path, accept));
    let Some(spec) = &d.checklist else {
        return;
    };
    let takes = match &spec.provenance.takes {
        None => "absent",
        Some(list) if list.contains(&writfold_core::bind::Issuer::Statement) => "statement",
        Some(_) => "narrowed",
    };
    out.push(place("takes", &d.id, &d.path, takes));
    let own = if spec.provenance.own { "own" } else { "absent" };
    out.push(place("evidence", &d.id, &d.path, own));
    let na = match spec.lists.na {
        None => "absent",
        Some(_) => "listed",
    };
    out.push(place("not_applicable", &d.id, &d.path, na));
}

/// The rows for the open and soaking places, grouped per key and stand,
/// and the trailer's `left_open=` and `soaking=`.
pub fn rows(found: &[Place], whole: bool) -> (Vec<Row>, Vec<(&'static str, String)>) {
    let judged: Vec<(&Place, Stand, &Permissive)> = (found.iter())
        .filter_map(|p| stand(p).map(|(s, row)| (p, s, row)))
        .collect();
    let account: Vec<Member> = (judged.iter())
        .map(|(_, s, _)| match s {
            Stand::Open => Member::Remainder,
            Stand::Closed | Stand::Soaking => Member::Judged,
        })
        .collect();
    let open = remainder(&account);
    let soaking = judged
        .iter()
        .filter(|(_, s, _)| *s == Stand::Soaking)
        .count();
    let mut out = Vec::new();
    for row in DEFAULTS {
        for (stand, kind) in [(Stand::Open, "left-open"), (Stand::Soaking, "soaking")] {
            let here: Vec<&Place> = (judged.iter())
                .filter(|(p, s, _)| *s == stand && p.key == row.key)
                .map(|(p, _, _)| *p)
                .collect();
            out.extend(grouped(kind, row, &here));
        }
    }
    let left = match search(whole, open > 0) {
        Fact::Met | Fact::Unmet if whole => open.to_string(),
        Fact::Met | Fact::Unmet | Fact::Unknown => "unknown".to_owned(),
    };
    let words = vec![("left_open", left), ("soaking", soaking.to_string())];
    (out, words)
}

/// One row for every place of one key that stands the same way: the
/// values, the count and the first three names, and the table's sentence.
fn grouped(kind: &'static str, row: &Permissive, here: &[&Place]) -> Option<Row> {
    let first = here.first()?;
    let mut values: Vec<&str> = here.iter().map(|p| p.value.as_str()).collect();
    values.sort_unstable();
    values.dedup();
    let names: Vec<&str> = here.iter().take(3).map(|p| p.name.as_str()).collect();
    let more = match here.len().saturating_sub(names.len()) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let at = match here.len() {
        1 => names.join(""),
        n => format!("in {n} places ({}): {}{more}", row.place, names.join(", ")),
    };
    let said = match kind {
        "soaking" => format!("judged and recorded, decides nothing; {}", row.passes),
        _ => row.passes.to_owned(),
    };
    let places: Vec<serde_json::Value> = (here.iter())
        .map(|p| json!({"name": p.name, "path": p.path, "value": p.value}))
        .collect();
    Some(Row {
        kind,
        id: row.key.to_owned(),
        text: format!("({}) {at}: {said}", values.join(", ")),
        path: Some(first.path.clone()),
        line: Some(1),
        section: Some("policy"),
        extra: vec![("places", json!(places))],
        ..Row::default()
    })
}
