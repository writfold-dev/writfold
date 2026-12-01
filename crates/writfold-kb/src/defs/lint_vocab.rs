//! `kb lint` of the references between vocabulary files (#276): a kind or
//! a relation names a lifecycle that has no file, and a relation's `from`
//! or `to` names a kind that has no file. Both are `ref.undefined`. A
//! name whose file exists but has errors is not reported again. (The
//! faults inside one file, such as an edge out of a final state, are the
//! readers' own: [`crate::vocab::decl`], [`crate::vocab::decl_life`].)
use super::lint::{File, Kind};
use super::{Check, Field};
use writfold_core::diag::suggest::{did_you_mean, suggest};
use writfold_core::diag::{Report, Severity, Span};

/// The names the vocabulary files define, by file kind.
fn stems(all: &[File], kind: Kind) -> Vec<&str> {
    all.iter()
        .filter(|f| f.kind == kind)
        .map(|f| f.stem.as_str())
        .collect()
}

fn undefined(
    c: &mut Check<'_>,
    span: Option<Span>,
    (what, name, dir): (&str, &str, &str),
    known: &[&str],
) {
    let why = format!("{what} {name:?} is not defined");
    let d = c.sink.push(Severity::Error, "ref.undefined", span, why);
    d.label = format!("no {dir}/{name}.toml");
    d.help = did_you_mean(&suggest(name, known), '`');
}

/// The `lifecycle` a kind or a relation names, when it has no file.
fn lifecycle(c: &mut Check<'_>, known: &[&str]) {
    let Field::Got(named) = c.text("lifecycle") else {
        return;
    };
    if !known.contains(&named.str()) {
        let dir = crate::vocab::LIFECYCLES;
        undefined(c, Some(named.span), ("lifecycle", named.str(), dir), known);
    }
}

/// The kinds in `from` and `to` that have no file.
fn ends(c: &mut Check<'_>, known: &[&str]) {
    for key in ["from", "to"] {
        let Field::Got(list) = c.list(key) else {
            continue;
        };
        for item in list.value.iter().filter(|i| !known.contains(&i.str())) {
            let dir = crate::vocab::KINDS;
            undefined(c, Some(item.span), ("kind", item.str(), dir), known);
        }
    }
}

fn clean(f: &File) -> bool {
    !writfold_core::diag::blocks(f.report.errors(), 0, false)
}

/// Every reference fault among the vocabulary files of `all`.
pub fn check(all: &[File]) -> Report {
    let kinds = stems(all, Kind::VocabKind);
    let lives = stems(all, Kind::VocabLifecycle);
    let mut report = Report::default();
    for f in all.iter().filter(|f| clean(f)) {
        if !matches!(f.kind, Kind::VocabKind | Kind::VocabRelation) {
            continue;
        }
        let mut c = Check::read(&f.shown, &f.text, "a vocabulary file");
        lifecycle(&mut c, &lives);
        if f.kind == Kind::VocabRelation {
            ends(&mut c, &kinds);
        }
        if !c.sink.found.is_empty() {
            report.extend(c.sink.report());
        }
    }
    report
}
