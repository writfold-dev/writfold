//! `kb lint` over guardrails (#318, RFC 2026-12-02-ontology-guardrails): a
//! gate a lifecycle's `[needs]` names has a definition (`ref.undefined`,
//! with a suggestion), and a command gate named there that never sees the
//! record it is run for is a warning (`policy.narrow-scope`: its receipt
//! would be about the repository, so a pass for one record would let
//! another through). A gate whose argv is `find --where EXPR` has its
//! expression read and checked against the vocabulary (`ref.undefined`
//! for a name no declaration speaks of, `value.form` for text that is not
//! an expression), each at the `argv` item that holds it. Diagnostics
//! only: no decision changes.
use super::refs::{Names, clean, gate_ref, push};
use super::{File, Kind};
use crate::defs::{Sink, Slot, Value, toml};
use crate::gate::def::Definition;
use crate::matching::{check::validate, expr::parse};
use crate::vocab::decl_life;
use writfold_sources::diag::{Report, Severity, Span};

/// The variable a gate's command finds its record in
/// ([`crate::matching::listing::RECORD_VAR`]).
const VAR: &str = crate::matching::listing::RECORD_VAR;

/// Whether a command gate's command can see the record it is run for: its
/// argv says `@record` or names the variable, or a script beside the
/// definition does.
fn sees_record(d: &Definition) -> bool {
    let named = |s: &str| s.contains(crate::matching::expr::RECORD) || s.contains(VAR);
    d.argv.iter().any(|a| named(a))
        || d.files.iter().any(|(path, _)| {
            crate::files::text(d.dir.join(path)).is_ok_and(|text| text.contains(VAR))
        })
}

fn definition(f: &File) -> Option<Definition> {
    crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()
}

/// Where the word `gate:<id>` is written after `from`.
fn word_span(text: &str, from: u32, word: &str) -> Option<Span> {
    let start = usize::try_from(from).ok()?;
    let at = text.get(start..)?.find(word)? + start;
    Some(Span::new(at, at + word.len()))
}

fn check_lifecycle_needs(
    sink: &mut Sink<'_>,
    f: &File,
    l: &crate::vocab::Lifecycle,
    owner: &str,
    n: &Names<'_>,
    all: &[File],
) {
    for need in &l.needs {
        for word in &need.gates {
            let Some(id) = word.strip_prefix("gate:") else {
                continue;
            };
            let span = word_span(&f.text, need.key.span.start, word)
                .or_else(|| word_span(&f.text, need.key.span.start, id));
            // A lifecycle's gate is always judged for a record, so an undefined
            // one is an error even with no repository in view.
            gate_ref(sink, f, n, (owner, id), span, true);
            let found = all
                .iter()
                .find(|g| g.kind == Kind::Gate && g.stem == id && clean(g));
            if let Some(d) = found.and_then(definition)
                && !(d.attested() || d.is_checklist() || d.run_record() || sees_record(&d))
            {
                let why = format!(
                    "gate `{id}` never sees the record: a pass for one record would let another through"
                );
                let help = format!(
                    "name `@record` in its `find --where` argv, or read ${VAR} in its command; {} must be about the record it guards",
                    d.path
                );
                push(
                    sink,
                    Severity::Warning,
                    span,
                    ("policy.unbound-subject", why, "owed on an edge".into()),
                    Some(help),
                );
            }
        }
    }
}

fn lifecycle(sink: &mut Sink<'_>, f: &File, n: &Names<'_>, all: &[File]) {
    let short = crate::vocab::names::split(&f.stem).1;
    let Ok(l) = decl_life::lifecycle(&f.text, short, &f.shown) else {
        return;
    };
    let owner = format!("lifecycle `{}`", f.stem);
    check_lifecycle_needs(sink, f, &l, &owner, n, all);
}

/// The expressions a gate's argv gives `--where`, each with the item that
/// holds it.
fn expressions(argv: &[String]) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut words = argv.iter().map(String::as_str).peekable();
    while let Some(word) = words.next() {
        if word == "--where"
            && let Some(next) = words.next()
        {
            out.push((next, next));
        } else if let Some(text) = word.strip_prefix("--where=") {
            out.push((text, word));
        }
    }
    out
}

fn query(sink: &mut Sink<'_>, f: &File, vocabulary: Option<&crate::vocab::Vocabulary>) {
    let Some(d) = definition(f) else { return };
    let is_find = d.argv.iter().any(|a| a == "find") && d.argv.iter().any(|a| a == "kb");
    if !is_find {
        return;
    }
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let Some(Slot::Value(v)) = doc.get("argv").map(|e| &e.value) else {
        return;
    };
    let Value::List(items) = &v.value else { return };
    for (text, item) in expressions(&d.argv) {
        let span = items.iter().find(|i| i.str() == item).map(|i| i.span);
        let (code, fault) = match parse(text) {
            Err(fault) => ("value.form", fault.to_string()),
            Ok(expr) => match validate(&expr, vocabulary) {
                Ok(()) => continue,
                Err(fault) => ("ref.undefined", fault.to_string()),
            },
        };
        let why = format!("the query of gate `{}` is refused: {fault}", f.stem);
        push(
            sink,
            Severity::Error,
            span,
            (code, why, "this gate would fail every run".into()),
            None,
        );
    }
}

/// Every fault the guardrails of `all` have.
pub(super) fn check(all: &[File], n: &Names<'_>) -> Report {
    let mut report = Report::default();
    let root = all
        .iter()
        .find(|f| {
            f.origin == crate::gate::def::Origin::Kb
                && (f.kind == Kind::Gate || f.shown.ends_with(".vocab"))
        })
        .and_then(|f| {
            if f.shown.ends_with(".vocab") {
                f.dir.ancestors().find(|a| a.join(".writfold").is_dir())
            } else {
                f.dir.parent()?.parent()
            }
        });
    let vocabulary = root.and_then(crate::vocab::load::load);
    for f in all.iter().filter(|f| clean(f)) {
        let mut sink = Sink::new(&f.shown, &f.text);
        match (f.kind, f.origin) {
            (Kind::VocabLifecycle, _) => lifecycle(&mut sink, f, n, all),
            (Kind::VocabKind, _) if f.shown.ends_with(".vocab") => {
                if let Some(v) = &vocabulary {
                    for lf in &v.lifecycles.files {
                        if lf.shown == f.shown
                            && let Ok(l) = &lf.value
                        {
                            let owner = format!("lifecycle `{}`", lf.qname());
                            check_lifecycle_needs(&mut sink, f, l, &owner, n, all);
                        }
                    }
                }
            }
            (Kind::Gate, crate::gate::def::Origin::Kb) => query(&mut sink, f, vocabulary.as_ref()),
            _ => {}
        }
        let found = sink.report();
        if !found.diagnostics.is_empty() {
            report.extend(found);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::expressions;

    #[test]
    fn where_is_found_in_both_spellings() {
        let argv: Vec<String> = ["writfold", "kb", "find", "--where", "is:a", "--where=is:b"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            expressions(&argv),
            [("is:a", "is:a"), ("is:b", "--where=is:b")]
        );
    }
}
