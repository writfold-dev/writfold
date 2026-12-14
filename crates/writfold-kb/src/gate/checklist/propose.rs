//! The `next:` line for a checklist's first owed item (#234): the one
//! command that would cover it, or make what covers it.
//!
//! A reference is proposed only when it answers the item alone under law P
//! ([`super::bound::answered`], which is `bind::answered_under`, with the
//! checklist's `takes`): every proposed reference is a witness
//! (`Calculus.answered_iff_witness`). Being present in the run is not
//! enough; that is how one note came to back fourteen gates. The
//! candidates are the gates of the run, the looks recorded `--for` the
//! item and the run's delivered reports; each is grounded now as `gate
//! cover` grounds it. In order:
//!
//! 1. up to three references that answer it: the cover command;
//! 2. a gate the item names, or its newest row stood on, that is not met:
//!    the command that meets it;
//! 3. an agent profile the item names: `agent prepare … --for gate.item`;
//! 4. otherwise: `observe … --for gate.item`, then cover with its path.
//!
//! Placeholders come from one closed list, [`PLACEHOLDERS`]. Choosing is
//! rendering over the kernel's answer, tested.
use super::bound::{Looks, allowed, answered};
use super::cover::Cited;
use super::spec::Item as Spec;
use crate::gate::def::Definition;
use crate::gate::ground::{self, Context};
use writfold_core::checklist::Outcome;
use writfold_core::grounding::Grounding;

/// Every placeholder a `next:` line may print.
pub const PLACEHOLDERS: [&str; 6] = ["TEXT", "FILE", "DIR", "URL", "KIND", "WHO"];
/// The most references proposed.
const MOST: usize = 3;

/// A candidate grounded now, as `gate cover` would record it.
fn cited(cx: &Context<'_, '_>, reference: &str) -> Option<Cited> {
    let r = ground::resolve(cx, reference).ok()?;
    (r.grounding != Grounding::Ungrounded).then(|| Cited {
        reference: reference.to_owned(),
        grounding: r.grounding,
        standing: r.standing,
        path: r.path,
    })
}

/// The run's delivered reports, newest first (at most twenty are tried).
fn reports(cx: &Context<'_, '_>) -> Vec<String> {
    let dir = cx.session.ws.root.join(cx.run_dir).join("deliveries");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
        .into_iter()
        .rev()
        .take(20)
        .map(|n| format!("delivery:{n}"))
        .collect()
}

/// The references of the run that answer `spec` alone, at most three.
fn witnesses(cx: &Context<'_, '_>, looks: &Looks<'_>, d: &Definition, spec: &Spec) -> Vec<String> {
    let takes = allowed(d, Outcome::Supported);
    let gates = (cx.plain.gates.iter()).map(|j| format!("gate:{}", j.definition.id));
    let made_for = (looks.observed.iter())
        .filter(|f| {
            f.parsed.as_ref().is_ok_and(|o| {
                o.item
                    .as_ref()
                    .is_some_and(|(g, i)| *g == d.id && *i == spec.id)
            })
        })
        .map(|f| f.path.clone());
    let mut out = Vec::new();
    for reference in gates.chain(made_for.rev()).chain(reports(cx)) {
        if out.len() == MOST {
            break;
        }
        let Some(c) = cited(cx, &reference) else {
            continue;
        };
        if answered(looks, (&d.id, spec), std::slice::from_ref(&c), true, &takes) {
            out.push(reference);
        }
    }
    out
}

/// The command that meets a gate that is not met.
fn meet(cx: &Context<'_, '_>, id: &str) -> Option<String> {
    let j = cx.plain.gates.iter().find(|j| j.definition.id == id)?;
    if j.met() {
        return None;
    }
    Some(crate::gate::status::command(&j.definition, &cx.filings.run))
}

/// The `next:` command for item `spec` of `d`, whose newest row cited
/// `cited`; `by` is `WHO`, or `agent:<type>` where the caller knows the
/// actor.
pub fn next(
    cx: &Context<'_, '_>,
    looks: &Looks<'_>,
    (d, spec): (&Definition, &Spec),
    cited: &[Cited],
    by: &str,
) -> String {
    let (gate, item) = (&d.id, &spec.id);
    let run = crate::emit::run_arg(&cx.filings.run);
    let found = witnesses(cx, looks, d, spec);
    if !found.is_empty() {
        return format!(
            "writfold kb gate cover {gate} {item} supported {} --by {by} {run}",
            found
                .iter()
                .map(|r| crate::emit::shell_word(r))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    // A gate the item names, or one its newest row stood on, not met now.
    let stood_on = cited
        .iter()
        .filter_map(|c| c.reference.trim().strip_prefix("gate:"));
    let gates = spec.from.iter().map(String::as_str).chain(stood_on);
    if let Some(command) = gates.into_iter().find_map(|g| meet(cx, g)) {
        return command;
    }
    if let Some(profile) = spec.agents.first() {
        return format!(
            "writfold kb agent prepare {profile} --input FILE --out DIR --for {gate}.{item} {run}"
        );
    }
    format!(
        "writfold kb observe --source KIND --locator TEXT --status ok --for {gate}.{item} {run}, then: writfold kb gate cover {gate} {item} supported FILE --by {by} {run} (FILE: the path it prints)"
    )
}

/// Whether a `next:` line uses only the closed list of placeholders: no
/// word of two or more capitals (or one ending in `…`) outside it, and no
/// `<…>` slot.
pub fn closed(line: &str) -> bool {
    !line.contains(['<', '>'])
        && line
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '…' || c == '_'))
            .filter(|w| {
                w.len() > 1
                    && w.chars()
                        .all(|c| c.is_ascii_uppercase() || c == '…' || c == '_')
            })
            .all(|w| PLACEHOLDERS.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::closed;

    #[test]
    fn only_the_closed_placeholders_pass() {
        assert!(closed(
            "writfold kb gate cover review errors supported gate:unit --by WHO"
        ));
        assert!(closed(
            "writfold kb observe --source KIND --locator TEXT --status ok --for review.x"
        ));
        assert!(!closed(
            "writfold kb gate cover review errors supported REF… --by WHO"
        ));
        assert!(!closed(
            "writfold kb gate cover review <item> supported ID --by WHO"
        ));
    }
}
