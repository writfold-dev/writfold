//! The passes over a whole vocabulary (#291), after each file parsed: the
//! names a file uses are declared ([`check`], here), a kind's parents and
//! fields agree ([`super::sema_kind`]) and a lifecycle's states and
//! `[needs]` make sense ([`super::sema_life`]). Run by `kb lint` and
//! `kb vocab check`. Every fault is a diagnostic at the place it was
//! written, with what was written and the one change that fixes it. No
//! pass changes what a record read or a write decides; that stays with
//! the kernels. Tested, with a golden diagnostic per message.
//!
//! Names are looked up in [`Names`], never compared as raw strings, so a
//! qualified name (a namespace's `infra.service`) is one change there.
use super::{Kind, Lifecycle, Relation};
use crate::defs::Sink;
use writfold_core::diag::suggest::{did_you_mean, suggest};
use writfold_core::diag::{Report, Severity, Span};

/// One parsed file with the text it was read from.
pub struct Ent<'a, T> {
    pub shown: &'a str,
    pub text: &'a str,
    pub decl: &'a T,
}

/// The names the vocabulary directories define: one per file, whether or
/// not the file parsed (a name whose file has errors is not undefined).
#[derive(Default)]
pub struct Names {
    pub kinds: Vec<String>,
    pub lifecycles: Vec<String>,
}

impl Names {
    pub fn has_kind(&self, name: &str) -> bool {
        self.kinds.iter().any(|k| k == name)
    }

    pub fn has_lifecycle(&self, name: &str) -> bool {
        self.lifecycles.iter().any(|l| l == name)
    }

    pub fn kind_choices(&self) -> Vec<&str> {
        self.kinds.iter().map(String::as_str).collect()
    }

    pub fn lifecycle_choices(&self) -> Vec<&str> {
        self.lifecycles.iter().map(String::as_str).collect()
    }
}

/// Every declaration that parsed.
#[derive(Default)]
pub struct Input<'a> {
    pub kinds: Vec<Ent<'a, Kind>>,
    pub relations: Vec<Ent<'a, Relation>>,
    pub lifecycles: Vec<Ent<'a, Lifecycle>>,
    pub names: Names,
}

impl<'a> Input<'a> {
    pub fn kind(&self, name: &str) -> Option<&Ent<'a, Kind>> {
        self.kinds.iter().find(|k| k.decl.name == name)
    }
}

/// `file.toml line N`, where a declaration of another file is.
pub(super) fn whence<T>(e: &Ent<'_, T>, span: Span) -> String {
    let at = Sink::new(e.shown, e.text).at(span);
    format!("{} line {}", e.shown, at.line)
}

/// `ref.undefined` for a name with no file.
pub(super) fn undefined(
    s: &mut Sink<'_>,
    span: Option<Span>,
    (what, name, dir): (&str, &str, &str),
    known: &[&str],
) {
    let why = format!("{what} {name:?} is not defined");
    let d = s.push(Severity::Error, "ref.undefined", span, why);
    d.label = format!("no {dir}/{name}.toml");
    d.help = did_you_mean(&suggest(name, known), '`');
    if d.help.is_none() {
        d.help = Some(format!("add {dir}/{name}.toml, or name one that exists"));
    }
}

fn lifecycle_ref(s: &mut Sink<'_>, (name, span): (&Option<String>, Option<Span>), input: &Input) {
    let Some(name) = name else { return };
    if !input.names.has_lifecycle(name) {
        let dir = super::LIFECYCLES;
        let known = input.names.lifecycle_choices();
        undefined(s, span, ("lifecycle", name, dir), &known);
    }
}

fn relation(s: &mut Sink<'_>, r: &Relation, input: &Input) {
    lifecycle_ref(s, (&r.lifecycle, r.lifecycle_at), input);
    for end in [&r.from, &r.to].into_iter().flatten() {
        for (word, span) in end.words.iter().zip(&end.spans) {
            if !input.names.has_kind(word) {
                let dir = super::KINDS;
                let known = input.names.kind_choices();
                undefined(s, Some(*span), ("kind", word, dir), &known);
            }
        }
    }
}

/// Every fault among the declarations of `input`.
pub fn check(input: &Input<'_>) -> Report {
    let mut report = Report::default();
    let mut add = |s: Sink<'_>| {
        if !s.found.is_empty() {
            report.extend(s.report());
        }
    };
    for e in &input.kinds {
        let mut s = Sink::new(e.shown, e.text);
        lifecycle_ref(&mut s, (&e.decl.lifecycle, e.decl.lifecycle_at), input);
        super::sema_kind::kind(&mut s, e, input);
        add(s);
    }
    for e in &input.relations {
        let mut s = Sink::new(e.shown, e.text);
        relation(&mut s, e.decl, input);
        add(s);
    }
    for e in &input.lifecycles {
        let mut s = Sink::new(e.shown, e.text);
        super::sema_life::lifecycle(&mut s, e.decl);
        add(s);
    }
    report
}

fn ents<'a, T>(group: &'a super::Group<T>) -> Vec<Ent<'a, T>> {
    let read = |f: &'a super::Parsed<T>| {
        let decl = f.value.as_ref().ok()?;
        Some(Ent {
            shown: f.shown.as_str(),
            text: f.text.as_str(),
            decl,
        })
    };
    group.files.iter().filter_map(read).collect()
}

/// Every fault among the declarations of a loaded vocabulary (`kb vocab
/// check`); the faults of files that did not parse are the readers'.
pub fn of_vocabulary(v: &super::Vocabulary) -> Report {
    let stems = |files: Vec<&str>| files.into_iter().map(str::to_owned).collect();
    let input = Input {
        kinds: ents(&v.kinds),
        relations: ents(&v.relations),
        lifecycles: ents(&v.lifecycles),
        names: Names {
            kinds: stems(v.kinds.files.iter().map(|f| f.stem.as_str()).collect()),
            lifecycles: stems(v.lifecycles.files.iter().map(|f| f.stem.as_str()).collect()),
        },
    };
    check(&input)
}
