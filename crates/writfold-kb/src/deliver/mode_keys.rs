//! The keys of a delivery mode file read one by one ([`super::mode_check`]):
//! its built-in `checks`, its one-line `description`, `waivable`, and the
//! closed `rendering` and `audience`; each fault at its position.
use super::config::BUILTIN;
use crate::defs::{Check, Field, Spanned, Text};
use crate::gate::def;
use writfold_sources::diag::suggest::{did_you_mean, suggest};

/// `checks`: `None` when absent (the mode's defaults); each name must be a
/// built-in check.
pub(super) fn checks(c: &mut Check<'_>) -> Option<Option<Vec<Spanned<Text>>>> {
    let checks = match c.list("checks") {
        Field::Absent => None,
        other => Some(other.got().map(|l| l.value)),
    };
    for check in checks
        .iter()
        .flatten()
        .flatten()
        .filter(|x| !BUILTIN.contains(&x.str()))
    {
        let why = format!(
            "{} is not a built-in check; list a gate under gates",
            check.str()
        );
        c.unknown_value(
            check.span,
            why,
            "not a built-in check",
            check.str(),
            &BUILTIN,
            '"',
        );
    }
    checks
}

/// `description`: one line; `Some(None)` when absent, `None` on a fault.
pub(super) fn description(c: &mut Check<'_>) -> Option<Option<String>> {
    match c.text("description") {
        Field::Got(d) if d.str().is_empty() || d.str().contains(['\n', '\r']) => {
            c.error(
                "value.form",
                Some(d.span),
                "description must be one line".into(),
            )
            .label("empty or several lines");
            None
        }
        other => other.got().map(|d| Some(d.value.text)).or(Some(None)),
    }
}

/// `waivable`: names of the mode's built-in checks and attest names; a mode
/// gate carries its own `accept`. `Some(None)` when absent, `None` on a
/// fault.
pub(super) fn waivable(
    c: &mut Check<'_>,
    declared: &[String],
    gates: &[&str],
    text: &str,
) -> Option<Option<(Vec<String>, u32)>> {
    let list = match c.list("waivable") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(l) => l.value,
    };
    let names: Vec<&str> = declared.iter().map(String::as_str).collect();
    let mut ok = true;
    for item in &list {
        if gates.contains(&item.str()) {
            let why = format!(
                "`{}` is a mode gate: set accept in {}/{}.toml",
                item.str(),
                def::DIR,
                item.str()
            );
            c.error("value.conflict", Some(item.span), why)
                .label("a mode gate");
            ok = false;
        } else if !names.contains(&item.str()) {
            let why = format!("`{}` is not an obligation of this mode", item.str());
            let d = c.error("ref.undefined", Some(item.span), why);
            d.label("not in checks or attest");
            d.help = did_you_mean(&suggest(item.str(), &names), '"');
            ok = false;
        }
    }
    let line = super::mode::key_line(text, "waivable");
    ok.then(|| Some((list.into_iter().map(|w| w.value.text).collect(), line)))
}

/// A text key from a closed set: `Some(None)` when absent, `None` on a
/// fault.
pub(super) fn closed(c: &mut Check<'_>, key: &str, set: &[&str]) -> Option<Option<String>> {
    match c.text(key) {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(v) if set.contains(&v.str()) => Some(Some(v.value.text)),
        Field::Got(v) => {
            let why = format!("`{key}` is {:?}, not one of {}", v.str(), set.join(", "));
            c.unknown_value(v.span, why, "not known", v.str(), set, '"');
            None
        }
    }
}

/// `prose`: the rule set `prose.rules` checks against, loaded from
/// `prose-<set>.toml`. Required when `checks` lists `prose.rules` and
/// refused otherwise. `Some(None)` when absent and not needed, `None` on a
/// fault.
pub(super) fn prose(
    c: &mut Check<'_>,
    root: &std::path::Path,
    listed: bool,
) -> Option<Option<super::prose::Rules>> {
    let set = match (c.text("prose"), listed) {
        (Field::Bad, _) => return None,
        (Field::Absent, false) => return Some(None),
        (Field::Absent, true) => {
            let why =
                "prose.rules needs prose = \"<set>\", naming .writfold/deliveries/prose-<set>.toml"
                    .to_owned();
            c.error("key.missing", None, why).label("no rule set");
            return None;
        }
        (Field::Got(v), false) => {
            let why = "`prose` names a rule set, but checks does not list prose.rules".to_owned();
            c.error("value.conflict", Some(v.span), why)
                .label("not checked");
            return None;
        }
        (Field::Got(v), true) => v,
    };
    let file = format!("prose-{}.toml", set.str());
    let loaded = match super::config::is_name(set.str()) {
        false => Err(format!("rule set {:?} must be [a-z0-9.-]", set.str())),
        true => match super::config::open(root, &file) {
            Ok(None) => Err(format!("no rule set: add {}/{file}", super::config::DIR)),
            Ok(Some((path, text))) => super::prose::check(set.str(), &path, &text).map_err(|r| {
                let first = r.diagnostics.first().map(|d| d.message.clone());
                format!("{file} has errors: {}", first.unwrap_or_default())
            }),
            Err(e) => Err(format!("{file} cannot be read: {e}")),
        },
    };
    match loaded {
        Ok(rules) => Some(Some(rules)),
        Err(why) => {
            c.error("ref.undefined", Some(set.span), why)
                .label("no usable rule set");
            None
        }
    }
}

/// `agent`: the profile `invocation.bound` accepts. Required when `checks`
/// lists `invocation.bound` and refused otherwise. `Some(None)` when absent
/// and not needed, `None` on a fault.
pub(super) fn agent(c: &mut Check<'_>, listed: bool) -> Option<Option<String>> {
    match (c.text("agent"), listed) {
        (Field::Bad, _) => None,
        (Field::Absent, false) => Some(None),
        (Field::Absent, true) => {
            let why = "invocation.bound needs agent = \"<id>\", naming .writfold/agents/<id>.toml"
                .to_owned();
            c.error("key.missing", None, why).label("no agent");
            None
        }
        (Field::Got(v), false) => {
            let why =
                "`agent` names a profile, but checks does not list invocation.bound".to_owned();
            c.error("value.conflict", Some(v.span), why)
                .label("not checked");
            None
        }
        (Field::Got(v), true) if !crate::write::is_slug(v.str()) => {
            let why = format!("{:?} is not an agent id", v.str());
            c.error("value.form", Some(v.span), why).label("not an id");
            None
        }
        (Field::Got(v), true) => Some(Some(v.value.text)),
    }
}

/// `excuse` (with `claims.accounted`, #221): the checklist gate whose rows
/// may excuse a bare block; a slug.
pub(super) fn excuse(c: &mut Check<'_>, accounted: bool) -> Option<Option<String>> {
    match (c.text("excuse"), accounted) {
        (Field::Absent, _) => Some(None),
        (Field::Bad, _) => None,
        (Field::Got(v), false) => {
            let why = "`excuse` needs claims.accounted in checks".to_owned();
            c.error("value.conflict", Some(v.span), why)
                .label("not checked");
            None
        }
        (Field::Got(v), true) if !crate::write::is_slug(v.str()) => {
            let why = format!("excuse {:?} is not a gate id", v.str());
            c.error("value.form", Some(v.span), why).label("not a slug");
            None
        }
        (Field::Got(v), true) => Some(Some(v.value.text)),
    }
}

/// `min_citations` (with `claims.cited-fresh`) and `status_tags` (with
/// `claims.accounted`), #189: each refused without its check.
pub(super) fn citations(
    c: &mut Check<'_>,
    cited: bool,
    accounted: bool,
) -> Option<(usize, Vec<String>)> {
    let min = match (c.int("min_citations", (1, 1000), 1), cited) {
        (Field::Absent, _) => Some(0),
        (Field::Bad, _) => None,
        (Field::Got(v), false) => {
            let why = "`min_citations` needs claims.cited-fresh in checks".to_owned();
            c.error("value.conflict", Some(v.span), why)
                .label("not checked");
            None
        }
        (Field::Got(v), true) => usize::try_from(v.value).ok(),
    };
    let tags = match (c.list("status_tags"), accounted) {
        (Field::Absent, _) => Some(Vec::new()),
        (Field::Bad, _) => None,
        (Field::Got(v), false) => {
            let why = "`status_tags` needs claims.accounted in checks".to_owned();
            c.error("value.conflict", Some(v.span), why)
                .label("not checked");
            None
        }
        (Field::Got(v), true) => {
            let bad = v.value.iter().find(|t| {
                !t.str()
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '-')
                    || t.str().is_empty()
            });
            match bad {
                Some(t) => {
                    let why = format!("{:?} is not a tag word ([a-z-])", t.str());
                    c.error("value.form", Some(t.span), why).label("not a tag");
                    None
                }
                None => Some(v.value.iter().map(|t| t.value.text.clone()).collect()),
            }
        }
    };
    Some((min?, tags?))
}

/// `checks.<part>` keys (#188): the built-in checks one part of a bundled
/// candidate takes in place of `checks`. Each name is a part name and each
/// check a built-in one; `None` on a fault.
pub(super) fn part_checks(c: &mut Check<'_>) -> Option<Vec<(String, Vec<String>)>> {
    let mut out = Some(Vec::new());
    for key in c.keys_with("checks.") {
        let part = key.trim_start_matches("checks.").to_owned();
        let Field::Got(list) = c.list(&key) else {
            out = None;
            continue;
        };
        if !super::parts::is_name(&part) {
            let why = format!("{part:?} is not a part name ([a-z0-9-])");
            let at = c.key_span(&key);
            c.error("value.form", at, why).label("not a part name");
            out = None;
        }
        for check in list
            .value
            .iter()
            .filter(|x| x.str() == super::config::BOUND)
        {
            let why =
                "invocation.bound judges the whole candidate: list it under checks".to_owned();
            c.error("value.conflict", Some(check.span), why)
                .label("not a per-part check");
            out = None;
        }
        for check in list.value.iter().filter(|x| !BUILTIN.contains(&x.str())) {
            let why = format!("{} is not a built-in check", check.str());
            c.unknown_value(
                check.span,
                why,
                "not a built-in check",
                check.str(),
                &BUILTIN,
                '"',
            );
            out = None;
        }
        if let Some(o) = out.as_mut() {
            let names = list.value.iter().map(|x| x.value.text.clone());
            o.push((part, names.collect()));
        }
    }
    out
}
